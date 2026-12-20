import json
F=[]
def add(source,concept,impls,what,severity,verdict,evidence):
    F.append(dict(concept=concept,implementations=impls,what=what,severity=severity,verdict=verdict,evidence=evidence,source=source))

add("r2-0#0","trigger of a run",
 ["crates/forge-check/src/change.rs:65 Request (owner of what a run is asked, with its inputs; Request::trigger :93 projects to sdk Trigger)",
  "crates/forge-app/src/hook/runtime/checks.rs:19 Asked{AfterEdit,Outside,TurnEnd} mapped to Request at :59-78 (copy)",
  "crates/forge-app/src/hook/decide/mod.rs:172 OutsideArea{Scratch,Elsewhere} mapped to sdk Area{Scratch,Outside} at checks.rs:61-64 (copy)",
  "crates/forge-app/src/check.rs:32 Scope{Changed,Since,All} mapped to Request at :89-92 and branched on again at :108-112 (copy)"],
 "DUP/DR3, extends the inventory's 'trigger kinds a check extension runs at' (sdk Trigger / packs RunsAt) with the session and CLI copies it lacks: the hook models the request again (Asked, with Outside as a second form of AfterEdit) and the area again (OutsideArea, two of sdk Area's three variants), and forge check keys its report shape and accept suggestion on its CLI Scope instead of the run's trigger. Nothing keeps the variant lists in step.",
 "drift","confirmed",
 "checks.rs:59-77 `Asked::Outside(file) => Request::AfterEdit { area: match file.area { OutsideArea::Scratch => Area::Scratch, OutsideArea::Elsewhere => Area::Outside }` ; check.rs:89-91 `Scope::Changed => Request::Commit, Scope::Since(reference) => Request::PullRequest{..}, Scope::All => Request::FullReport`; check.rs:107-111 `match flags.scope { Scope::All => full_report(..), Scope::Changed | Scope::Since(_) => person_report(..) }` and `if flags.scope == Scope::Changed && result.status == RunStatus::Fail`.")

add("r2-0#1","whether a run may download",
 ["crates/forge-check/src/policy.rs:204 RunPolicy.downloads (sdk Downloads; Forbidden for after-edit :300, Allowed for change runs :323) — reaches only pack code (crates/forge-check/src/exec/action/code.rs:179)",
  "crates/forge-tools/src/provision.rs:66 NetPolicy + :76 NetPolicy::decide (owner of what the invocation may actually download, FORGE_NO_DOWNLOAD applied)",
  "crates/forge-app/src/hook/runtime/checks.rs:53-56 net chosen from Asked (copy of the per-trigger cell)",
  "crates/forge-extensions/src/kubernetes/helm/lint.rs:81 reads req.downloads to decide whether kubeconform may fetch its schemas"],
 "DUP/INV2 with DIFFERENCE: two answers to 'may this run download': the run policy's Downloads cell (what pack code is told) and the invocation's NetPolicy (what provisioning obeys); they are decided separately and FORGE_NO_DOWNLOAD reaches only NetPolicy. Input: FORGE_NO_DOWNLOAD=1 and `forge check --all` (or a turn-end run) on a repository with a helm chart: NetPolicy is CacheOnly(Disabled), but request.downloads is Allowed, so helm/lint runs `kubeconform validate`, which downloads its schemas, while the person switched downloads off.",
 "defect","confirmed",
 "policy.rs:323 `downloads: Downloads::Allowed` (change runs) and :300 `Downloads::Forbidden`; code.rs:179 `downloads: exec.policy.downloads`; provision.rs:76-79 `match downloads { Switch::Off => NetPolicy::CacheOnly(Offline::Disabled), Switch::On => wants }`; helm/lint.rs:81-90 `match call.req.downloads { Downloads::Allowed => { let validate = ToolCall::new(KUBECONFORM, \"validate\") ...`; grep: no other reader of RunPolicy.downloads.")

add("r2-0#4","note of an unavailable tool given to pack code",
 ["crates/forge-tools/src/resolve.rs:162 Unavailable::note (owner: kind MissingTool/NotEnforced, next `forge apply` for PinMissing, next for NotInstalled)",
  "crates/forge-check/src/exec/action/code.rs:131 ToolSlot::Unavailable { why: u.to_string() } (copy: keeps only the text)",
  "crates/forge-extensions/src/support/mod.rs:74 ExtError::into_response: ToolUnavailable -> ActionResponse::skipped(\"{tool} is unavailable: {why}\")",
  "crates/forge-tools/src/sdk.rs:219 sdk_note (core Note -> sdk Note, drops subject and next)"],
 "DUP with DIFFERENCE: an unavailable tool is turned into its note in forge-tools (kind + next step), but the tool slot handed to pack code carries only the Display text, and the extension turns it into a skip of its own wording. Input: a rule whose extension declares a pinned tool whose pin is missing: the person gets `skipped: <tool> is unavailable: ...` (Skip::ByAction, kind NotEnforced) with no `next: forge apply`, while the same missing tool behind a rule's own tool or shell action gives a MissingTool note with `next: forge apply` (shell.rs:236, tool.rs:25). sdk_note drops `next` the same way for refusals an extension's ToolCall gets. (The candidate's path via sdk_note for PinMissing is wrong: PackTools::call refuses through req.tool() first; the loss happens at the slot.)",
 "defect","confirmed",
 "resolve.rs:166-170 `Unavailable::PinMissing { .. } => note.next(NextBy::Person, \"forge apply\")`; code.rs:131 `Err(u) => ToolSlot::Unavailable { why: u.to_string() }`; sdk.rs:44-45 `// an unavailable tool is the request's to say (ToolUnavailable)  req.tool(&call.tool)?;`; support/mod.rs:74-76 `ExtError::Sdk(SdkError::ToolUnavailable { tool, why }) => ActionResponse::skipped(format!(\"{tool} is unavailable: {why}\"))`; outcome.rs:80 `Skip::ByAction(why) => note(NoteKind::NotEnforced, format!(\"skipped: {why}\"))`; sdk.rs:228 `sdk::Note { kind, text: n.text.clone() }`.")

add("r2-0#5","column of a finding relayed by pack code",
 ["crates/forge-core/src/output.rs:26 Position{line,column} (owner)",
  "crates/forge-tools/src/read/mod.rs:140 Hit::finding (keeps the column)",
  "crates/forge-sdk/src/tools.rs:91 ToolFinding{.., column, ..} (column handed to pack code)",
  "crates/forge-sdk/src/action.rs:429 Location{Line{file,line},File,Files,Nowhere} (no column)",
  "crates/forge-extensions/src/support/mod.rs:226 Call::at_line (drops the column)"],
 "DIFFERENCE not in the inventory's candidate/location rows: the column a tool reader reads reaches pack code in ToolFinding, but the SDK's Candidate location has no column, so a finding relayed by an extension loses it. Input: kubeconform/openapi/any extension relaying a ToolFinding with column 5: `forge check --json` shows no column, while the same tool behind a rule's own tool action shows `column: 5`.",
 "drift","confirmed",
 "read/mod.rs:143 `position: self.line.map(|line| Position { line, column: self.column })`; sdk.rs:151-154 `ToolFinding { file: h.path, line: h.line, column: h.column, ..}`; action.rs:431-440 `Line { file: String, line: u32 }`; support/mod.rs:227-231 `line => Location::Line { file: file.to_owned(), line }`.")

add("r2-0#8","call of a declared tool's operation and its answer",
 ["crates/forge-tools/src/ops.rs:30 OpCall{tool: ToolId, op: OpName, args} + :117 OpInputs (owner)",
  "crates/forge-sdk/src/tools.rs:27 ToolCall{tool: String, op: String, args, codes, files, base, dir} (copy over the pack boundary, unparsed ids)",
  "crates/forge-sdk/src/tools.rs:143 ToolAnswer{Read,Passed,Skipped} vs crates/forge-tools/src/read/mod.rs:159 ReadOutcome{Hits,Skipped} (copy)",
  "crates/forge-tools/src/sdk.rs:42-68,140-160 hand conversion (glue)"],
 "DUP/DR1: the operation call is modelled twice (typed OpCall+OpInputs in forge-tools, string ToolCall in forge-sdk) and its answer twice (ReadOutcome, ToolAnswer); forge-tools/sdk.rs parses the strings and copies field by field at every call instead of the SDK carrying the typed call.",
 "smell","confirmed",
 "ops.rs:30-37 `pub struct OpCall { pub tool: ToolId, pub op: OpName, pub args: Vec<String> }`; tools.rs:27-43 `pub struct ToolCall { pub tool: String, pub op: String, pub args: Vec<String>, pub codes, pub files, pub base, pub dir }`; sdk.rs:46-59 `ToolId::parse(&call.tool)`, `OpName::parse(&call.op)`, `&OpCall { tool: id, op: op.clone(), args }`; read/mod.rs:159 `pub enum ReadOutcome { Hits(Vec<Hit>), Skipped(Note) }` vs tools.rs:143 `pub enum ToolAnswer { Read(..), Passed(..), Skipped(Note) }`.")

add("r2-0#11","value at a dot path of a hook's input",
 ["crates/forge-core/src/keypath.rs:56 KeyPath (owner: parse, value, matches)",
  "crates/forge-capabilities/src/triggers.rs:42 DotPath (copy: its own split('.') parse at :47 and walk at :57)"],
 "DUP: capability triggers parse and walk dotted paths into a hook's JSON input with their own DotPath, a subset of core KeyPath (no alternatives, wildcards or filters). The inventory lists DotPath only as VIS and as single-owner rows; the other walkers of the candidate (pack KeyPath strings, ConfigPlace split, pypi at_key) are already in it.",
 "smell","confirmed",
 "triggers.rs:47-52 `let parts: Vec<String> = s.split('.').map(str::to_owned).collect(); if parts.iter().any(String::is_empty) { return Err(..) }`; :57-58 `self.0.iter().try_fold(v, |v, k| v.get(k))`; keypath.rs:94-109 KeyPath::value/matches.")

add("r2-0#17","decision of an item as forge.yaml writes it",
 ["crates/forge-packs/src/model/project.rs:22 Decision{Project,Personal,Off(String)} (owner: the reader's shape, serde lowercase)",
  "crates/forge-app/src/forge_yaml.rs:17 Entry{Project,Personal,Off} and Entry::line :35 (copy: the same three words and `{off: ..}` form written by hand)",
  "crates/forge-app/src/pack/project.rs:21 case_config (copy: decisions written as JSON for test cases)"],
 "DUP/INV1: the decision vocabulary of forge.yaml (`project`, `personal`, `{off: <reason>}`) is read through forge-packs' Decision and written through forge-app's own Entry enum with hand-formatted text; a change of the reader's syntax (a renamed word, a new field) is not followed by the writer and nothing tests the round trip in one place.",
 "drift","confirmed",
 "model/project.rs:20-29 `#[serde(rename_all = \"lowercase\", deny_unknown_fields)] pub enum Decision { Project, Personal, Off(String) }`; forge_yaml.rs:35-41 `Entry::Project(id) => format!(\"{id}: project\"), Entry::Personal(id) => format!(\"{id}: personal\"), Entry::Off(id, reason) => format!(\"{id}: {{off: {}}}\", serde_json::to_string(reason)...)`.")

add("r2-0#18","how a language server is launched",
 ["crates/forge-sdk/src/types.rs:389 ServerLaunch (owner)",
  "crates/forge-services/src/types/config.rs:25 Launched{command,server,settings,initialization,unresolved} (copy of five of its fields)",
  "crates/forge-services/src/types/service/mod.rs:249-260 ServerLaunch built field by field from Launched (glue)",
  "crates/forge-services/src/types/config.rs:58 Language.folder, :72 TypesConfig.folder, :92 TypesInput.folder (one folder kept three times, made equal by TypesConfig::instance :291)"],
 "DUP: Launched is ServerLaunch minus root/folder/unit/log/files, copied field by field at start; the folder a server opens is held in three structs. Service::start reads the folder from TypesConfig.folder, not Language.folder, so it is right only because instance() copies language.folder into config.folder; a service built without instance() opens the unit's folder for a `root: repository` server.",
 "smell","confirmed",
 "config.rs:25-36 Launched fields; service/mod.rs:249-260 `ServerLaunch { root: self.config.root.clone(), folder: self.config.root.join(&self.config.folder), .., command: launched.command, server: launched.server, settings: launched.settings, initialization: launched.initialization, unresolved: launched.unresolved, ..}`; config.rs:264 `language.folder = if repository { String::new() } else { input.folder.clone() }`; :291 `folder: language.folder.clone()`.")

add("r2-0#19","lifecycle of a type service's server",
 ["crates/forge-sdk/src/types.rs:296 TypeServer trait (owner: describe, alive, stop, served, relay ...)",
  "crates/forge-ecosystems/src/lsp.rs:21 Protocol trait (copy of describe, alive, stop, served, relay)",
  "crates/forge-ecosystems/src/type_server.rs:280-377 TypeService forwarding each to its Protocol (glue)"],
 "DUP with DIFFERENCE: two traits declare the same lifecycle methods for the same server, one forwarding to the other, and each has its own default refusal of a served operation with a different text. Input: a served operation asked of a server that answers none: through the SDK default `this server answers no served operation`, through Protocol's default `<name version> answers no served operation`. Two types are also named Lsp (inventory has only that NAME).",
 "smell","confirmed",
 "types.rs:313-315 `Err(ServerError::Failed(\"this server answers no served operation\".to_owned()))`; lsp.rs:46-48 `Err(ServerError::Failed(format!(\"{} answers no served operation\", self.describe())))`; type_server.rs:280-290 `fn describe(&self) -> String { self.server.describe() } fn alive .. self.server.alive() fn stop .. self.server.stop()`; :375-377 relay forwarded.")

add("r2-0#22","verdict of a Stop run that did not run",
 ["crates/forge-check/src/policy.rs:162 RunStatus{Pass,Fail,AdviceOnly,NotRun} (owner)",
  "crates/forge-app/src/hook/turn.rs:302 RunVerdict{Fails,Advises,Passes} via crates/forge-app/src/hook/runtime/checks.rs:85-89 (copy: NotRun folded into Passes)"],
 "ERR/DUP: the session re-types the run status and maps NotRun to Passes, so a run that could not run would be recorded as StopOutcome::Passed and let the agent stop silently. Not observable today: the only Ok(NotRun) result (run.rs:184, staged changes not put back) comes from commit runs, which hooks never ask; errors reach Stop as Err. The mapping still decides a meaning for a status it has no case for.",
 "smell","confirmed",
 "checks.rs:86-88 `RunStatus::Fail => RunVerdict::Fails, RunStatus::AdviceOnly => RunVerdict::Advises, RunStatus::Pass | RunStatus::NotRun => RunVerdict::Passes`; turn.rs:417-419 `RunVerdict::Passes => { stops.outcomes.insert(.., StopOutcome::Passed); None }`; run.rs:182-185 `if let Err(e) = restored { result.status = RunStatus::NotRun; ..}` (only when staged).")

add("r2-1#20","did-not-start text of a language server",
 ["crates/forge-services/src/error.rs:24 ServiceError::Failed `{label} did not start: {why}` (owner)",
  "crates/forge-services/src/types/service/mod.rs:199 and :204 the same text as String (copies)",
  "crates/forge-services/src/types/service/mod.rs:275 log line `{lang} did not start: {e}` (copy)",
  "crates/forge-sdk/src/lsp.rs:52 and crates/forge-ecosystems/src/typescript/tsserver.rs:69 did_not_start closures (copies, already in the inventory)"],
 "DUP/DR7 with DIFFERENCE: Service::server returns Strings re-typing ServiceError::Failed's text instead of the typed error, and the reason it wraps already carries the SDK's own prefix. Input: ty's process cannot be spawned: Lsp::start fails with `ty did not start: <io error>`, start() stores that as the supervisor's why (StartFailed(e.to_string())), and server() answers `<label> did not start: ty did not start: <io error>`.",
 "defect","confirmed",
 "service/mod.rs:198-205 `return Err(format!(\"{label} did not start: {why}\"))` / `Some(why) => format!(\"{label} did not start: {why}\")`; :274-276 `self.log.line(&format!(\"{lang} did not start: {e}\")); return Event::StartFailed(e.to_string());`; sdk lsp.rs:52 `ServerError::Failed(format!(\"{name} did not start: {e}\"))`; sdk types.rs:291 `#[error(\"{0}\")] Failed(String)`; service/mod.rs:72-74 failure() returns the supervisor's why.")

add("r2-1#22","unreadable-request text",
 ["crates/forge-cli/src/internal.rs:45 format!(\"unreadable request: {e}\")",
  "crates/forge-services/src/types/client.rs:240 and :246 TypesError::Unreadable(format!(\"unreadable request: {e}\"))",
  "crates/forge-services/src/types/service/connections.rs:174 Response::failed(Failure::Unreadable, format!(\"unreadable request: {e}\"))",
  "crates/forge-services/src/types/client.rs:43 TypesError::Unreadable(String) `{0}` (type with no text of its own)"],
 "DUP/DR7: the `unreadable request:` wording is formatted into strings at four sites while typed Unreadable variants exist and carry the prefix in their payload; the same variant also carries `no status` (client.rs:140,145,151) and an answer serialisation error (client.rs:248) without the prefix, so its text depends on the site.",
 "smell","confirmed",
 "grep `unreadable request` -> internal.rs:45, client.rs:240, client.rs:246, connections.rs:174; client.rs:42-43 `#[error(\"{0}\")] Unreadable(String)`; client.rs:248 `.map_err(|e| TypesError::Unreadable(e.to_string()))`.")

add("r2-1#24","repository of the working directory when git cannot run",
 ["crates/forge-core/src/world/git.rs:115 Git::toplevel (owner: Failed -> NotARepository, Proc errors kept)",
  "crates/forge-app/src/project.rs:59 repository: toplevel(..).map_err(|_| AppError::NotInRepository) (copy that drops the error)"],
 "ERR: forge-app collapses every error of `git rev-parse --show-toplevel` into `not inside a git repository`, including the ProcError core keeps apart (spawn failure, timeout). Input: git installed but `git rev-parse` cannot be started (EMFILE, a timeout on a slow network file system): the person is told they are outside a repository. The AppError-restating-core-texts part of the candidate is already in the inventory (fresh-r0 #9-11).",
 "smell","confirmed",
 "project.rs:56-59 `world.git.executable().map_err(|_| AppError::NoGit)?; ... world.git.toplevel(&cwd).map_err(|_| AppError::NotInRepository)`; git.rs:117-120 `Err(GitError::Failed { .. }) => Err(GitError::NotARepository(..)), Err(e) => Err(e)` with git.rs:34-35 `Proc(#[from] ProcError)`.")

add("r2-1#35","name of the selector configuration file",
 ["crates/forge-core/src/world/home.rs:295 Home::selector_configuration `<config>/selector.yaml` (owner of the person's file)",
  "crates/forge-capabilities/src/config.rs:15-17 include_str!(\"../data/selector.yaml\") and SHIPPED_NAME = \"selector.yaml\" (copy, for messages)"],
 "DUP/LIT: `selector.yaml` is spelled in forge-core and twice in forge-capabilities; a rename of the person's file leaves messages naming the old one.",
 "smell","confirmed",
 "home.rs:294-295 `self.config_root().map(|c| c.join(\"selector.yaml\"))`; config.rs:15 `const SHIPPED: &str = include_str!(\"../data/selector.yaml\");` :17 `const SHIPPED_NAME: &str = \"selector.yaml\";`.")

add("r2-1#39","whether a named role is loaded",
 ["crates/forge-packs/src/load/globs.rs:53-56 patterns: `no role {role} is loaded` as an error (owner for scope patterns)",
  "crates/forge-packs/src/model/project.rs:194-196 role change: `no role {role} is loaded` as a note (copy)"],
 "DUP: 'is this role loaded' and its sentence are decided twice in forge-packs (a rule scope fails to load, a forge.yaml role change gets a note); the text is typed in both places.",
 "smell","confirmed",
 "globs.rs:54-56 `if !roles.contains(&role) { return Err(format!(\"no role {role} is loaded\")); }`; model/project.rs:194-196 `if self.catalog.role(&role).is_none() { return self.note(pointer, format!(\"no role {role} is loaded\")); }`.")

add("r2-1#42","note of a check that did not check",
 ["crates/forge-check/src/outcome.rs:76 Skip::DoesNotCompile -> ForgeFailure `not checked: {why}` (owner of skip notes)",
  "crates/forge-check/src/exec/astgrep.rs:190 Verdict::Unchecked -> NotEnforced `not checked: {why}` (copy, built outside outcome)"],
 "DUP/DR2: the same `not checked:` sentence maps to two note kinds, and astgrep builds its note itself instead of through outcome's skip-to-note function. Input: a rule whose pattern does not compile -> `not checked: ..` ForgeFailure (status line `⚠ failed`); an ast-grep match the type service cannot settle -> `not checked: ..` NotEnforced (status line `◐ not checked here`).",
 "smell","confirmed",
 "outcome.rs:76 `Skip::DoesNotCompile(why) => note(NoteKind::ForgeFailure, format!(\"not checked: {why}\"))`; astgrep.rs:189-191 `Verdict::Unchecked { why } => { let note = Note::new(NoteKind::NotEnforced, format!(\"not checked: {why}\")).about(..)`.")

add("r2-2#15","JSON state file read and written",
 ["crates/forge-app/src/hook/store.rs:139 write_json / :145 read_json (owner: private mode, corrupt file is an error)",
  "crates/forge-tools/src/versions.rs:77 load / :137 save (copy: corrupt -> empty, default mode)",
  "crates/forge-tools/src/provision.rs:413 failures / :430 remember (copy: corrupt -> empty, every error ignored)",
  "crates/forge-services/src/start.rs:60 load_record / :68 save_record (copy: corrupt -> never started; create_dir_all before write_atomic)"],
 "DUP with DIFFERENCE: four state stores each implement read-JSON / atomic-write. Input: a state file truncated by a crash: the session store fails with HookError::Stored, the version cache, install-failure memory and supervision record read it as empty; and the session store writes 0600 while the others write with the umask. The inventory has the ERR halves (fresh-r0 #22) and the redundant create_dir_all, not the one-owner question.",
 "drift","confirmed",
 "store.rs:139-150 `write_atomic_mode(path, &bytes, Mode::Set(PRIVATE_FILE))` / `serde_json::from_slice(&bytes).map_err(|e| HookError::Stored{..})`; versions.rs:79 `fs::read(&self.file).ok().and_then(|b| serde_json::from_slice(&b).ok())`; provision.rs:414 `.ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()`; start.rs:60-63 `.ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| Supervisor::new(label))`.")

add("r2-2#24","command line shown from a unit's directory",
 ["crates/forge-check/src/exec/action.rs:215 command_line (owner; used by crates/forge-check/src/exec/shell.rs:39 and crates/forge-check/src/exec/action/once.rs:69)"],
 "DEFECT: the unit directory is put into the shown command unquoted while the line itself is shell-quoted. Input: a unit at `my pkg` (a directory with a space holding a manifest): the note shows `(cd my pkg && ruff check ...)`, which the person cannot paste; forge_core::shell::quote exists.",
 "defect","confirmed",
 "action.rs:214-216 `if unit.is_empty() { line.to_owned() } else { format!(\"(cd {unit} && {line})\") }`; shell.rs:39 `command_line(&job.unit.dir, &text)`; once.rs:69 `command_line(&job.unit.dir, &self.bound.invocation(&runner, &inputs).display())`.")

add("r2-2#32","key of a kept answer of a command",
 ["crates/forge-tools/src/versions.rs:85 VersionCache::key `identity|args.join(\" \")` (owner of the cache)",
  "crates/forge-tools/src/provided.rs:61 `provided|dir|argv.join(\" \")|identities` (copy)",
  "crates/forge-app/src/environments.rs:280 `ask|dir|run.join(\" \")|inputs` (copy)",
  "crates/forge-tools/src/resolve.rs:601 per-run key `argv.join(\" \")|args.join(\" \")` (copy)"],
 "DUP with DIFFERENCE: the key of 'the answer of this command while its inputs are unchanged' is composed four ways, each joining argv with spaces, so different commands share a key. Input: argv [\"tool\", \"a b\"] and [\"tool\", \"a\", \"b\"] give the same key `tool a b`, and the second is answered the first's kept output.",
 "drift","confirmed",
 "versions.rs:85-86 `format!(\"{}|{}\", identity.0, args.join(\" \"))`; provided.rs:61 `format!(\"provided|{}|{}|{}\", dir.display(), argv.join(\" \"), crate::launch::identities(&globs))`; environments.rs:280 `format!(\"ask|{}|{}|{}\", dir.display(), run.join(\" \"), self.inputs(unit, inputs))`; resolve.rs:601 `format!(\"{}|{}\", found.argv.join(\" \"), read.args.join(\" \"))`.")

add("r2-2#34","unique scratch name in this process",
 ["crates/forge-check/src/run.rs:169 `{pid}-{nanos}` run id",
  "crates/forge-app/src/audit.rs:160 and :234 `forge_audit_{pid}_{n}`",
  "crates/forge-app/src/pack/test.rs:56 `forge-pack-test-{pid}`",
  "crates/forge-app/src/hook/runtime/types.rs:205 copies/<pid>",
  "crates/forge-model/src/ports.rs:111 `.memory.{pid}`",
  "crates/forge-services/src/socket.rs:38 `link-{pid}`",
  "crates/forge-app/src/check.rs:97 holder `check-{pid}`"],
 "DUP: seven ad-hoc std::process::id() naming schemes for 'a name no other user of this directory has'; no owner (forge-core has tempfile). Two threads of one process (the type service host, parallel jobs) get the same pid-only name: types.rs:205 copies/<pid> for two concurrent checks in one hook process, ports.rs:111 `.memory.<pid>` for two writers.",
 "smell","confirmed",
 "grep `process::id()` in product code: check.rs:97, audit.rs:160, audit.rs:234, pack/test.rs:56, hook/runtime/types.rs:205, forge-model/src/ports.rs:111, forge-check/src/run.rs:169, forge-services/src/socket.rs:38 (debug.rs:14, lsp.rs:40, host.rs:64 are identities, not names).")

add("r2-2#63","directory removed when its holder ends",
 ["crates/forge-check/src/scratch.rs:26 Scratch Drop remove_dir_all",
  "crates/forge-app/src/hook/runtime/types.rs:145 Copies Drop remove_dir_all + empty parent (copy)"],
 "DUP: two hand-written Drop guards remove a directory made for one run/check, each ignoring the failure; forge-core already depends on tempfile (TempDir) but owns no such guard. (The candidate's third, audit.rs:326 Written, removes files written into the working tree: a different concept already in the inventory as fresh-r1 #27.)",
 "smell","confirmed",
 "scratch.rs:26-30 `impl Drop for Scratch { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }`; types.rs:145-151 `impl Drop for Copies { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); .. remove_dir(parent) } }`; forge-core/Cargo.toml:33 `tempfile.workspace = true`, not a dependency of forge-check or forge-app.")

add("r2-3#14","repository path of the hook's working directory",
 ["crates/forge-core/src/relpath.rs:7 relative_to (owner, lexical)",
  "crates/forge-app/src/hook/scope.rs:107-131 resolve_at: root canonicalized (`start = cwd.canonicalize()`, `root = nearest(&start, &top)`), Scope.cwd kept as given",
  "crates/forge-app/src/hook/runtime/planning.rs:230 here = relative_to(scope.root(), &scope.cwd).unwrap_or_default() (delegate on mismatched forms)"],
 "DEFECT not in the inventory's 'repository path of an absolute path' rows (which cover exec.rs/capability.rs): the hook guard compares a canonical root with the raw envelope cwd. Input (macOS): repository at /tmp/r (/tmp -> /private/tmp), Claude Code's cwd /tmp/r/sub: root /private/tmp/r, relative_to gives None, `here` is '' and the policies placed only in unit 'sub' are not applied to the call.",
 "defect","confirmed",
 "scope.rs:113-115 `let top = top.canonicalize().unwrap_or(top); let start = cwd.canonicalize().unwrap_or_else(|_| cwd.clone()); let root = nearest(&start, &top)?;` and :131 `Scope { .., cwd }` (the uncanonicalized one); planning.rs:230 `let here = forge_core::relpath::relative_to(self.scope.root(), &self.scope.cwd).unwrap_or_default();` then `.filter(|p| p.at.covers(&here))`.")

add("r2-3#19","session directory from Claude Code's input",
 ["crates/forge-app/src/host/wire.rs:223 Envelope cwd = input.cwd if absolute (owner, host module)",
  "crates/forge-app/src/hook/statusline.rs:17-21 workspace.current_dir, else cwd (copy outside host, other precedence)"],
 "DUP/INV7 with DIFFERENCE (the inventory has only the INV7 smell): the status line reads Claude Code's JSON itself and prefers workspace.current_dir over cwd, the hooks take cwd. Input: a status line input whose workspace.current_dir and cwd differ: the status line resolves another scope (another project, another session store) than the hooks of the same session. Unparsable input also becomes {} (unwrap_or_default).",
 "drift","confirmed",
 "statusline.rs:16-21 `let v: Value = serde_json::from_slice(input).unwrap_or_default(); let cwd = v[\"workspace\"][\"current_dir\"].as_str().or_else(|| v[\"cwd\"].as_str())`; wire.rs:223 `cwd: input.cwd.as_deref().map(PathBuf::from).filter(|p| p.is_absolute())`.")

add("r2-3#23","whether a planned item binds someone here",
 ["crates/forge-model/src/plan.rs:408 rule units emptied for Audience::Nobody (owner, rules only); :265/:289 is_active is placement only",
  "crates/forge-app/src/report/sources/rules.rs:118 `r.is_active() && r.binding.audience() != Audience::Nobody` (copy)",
  "crates/forge-app/src/hook/cache.rs:209 policies filtered by audience (copy)",
  "crates/forge-app/src/catalogue.rs:21 and crates/forge-capabilities/src/gates.rs:43 `placement.at().is_some() && binding.audience() != Nobody` (copies)",
  "crates/forge-app/src/hook/cache.rs:222, hook/runtime/mod.rs:324, hook/runtime/types.rs:175 (already in the inventory, g03 DR2)"],
 "DUP/DR2: the plan has no answer to 'active and binding someone' (is_active is placement only; only rule units are pre-emptied), so the report, the session plan's policies, catalogues and capabilities each compose placement and audience themselves. Extends the inventory's hook-only rows with four more places; agree today.",
 "drift","confirmed",
 "plan.rs:265-267 `pub fn is_active(&self) -> bool { self.placement.at().is_some() }`; plan.rs:407-409 `if r.binding.audience() != Audience::Nobody { r.units = placer.rule_units(r); }`; grep `Audience::Nobody`: rules.rs:118, cache.rs:209, catalogue.rs:21, gates.rs:43 besides the three hook sites.")

add("r2-3#28","notes meaning a rule is not covered here",
 ["crates/forge-app/src/check.rs:391 uncovered = [MissingTool, NotEnforced, ForgeFailure] (forge check --all report)",
  "crates/forge-app/src/hook/statusline.rs:33-37 unchecked = MissingTool | NotEnforced, ForgeFailure apart (copy)"],
 "DUP with DIFFERENCE: which note kinds mean 'a rule is not covered here' is listed twice and the lists differ. Input: a ForgeFailure note (a pattern that does not compile): `forge check --all` lists it under `Not covered (install what is missing ...)`, the status line shows `forge ⚠ failed` and does not count it as not checked.",
 "smell","confirmed",
 "check.rs:391 `let uncovered = [NoteKind::MissingTool, NoteKind::NotEnforced, NoteKind::ForgeFailure];`; statusline.rs:35 `.filter(|n| matches!(n.kind, NoteKind::MissingTool | NoteKind::NotEnforced))` and :39 `LastStop::Clear if has(NoteKind::ForgeFailure) => \"forge ⚠ failed (forge status)\"`.")

json.dump({"fresh":F},open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/conv/fresh-r2.json','w'),indent=1,ensure_ascii=False)
print(len(F))
