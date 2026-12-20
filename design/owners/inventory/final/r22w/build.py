import json
C=[]
def add(concept, impls, what, severity, code, family, at, others, evidence, inp=""):
    C.append(dict(concept=concept, implementations=impls, what=what, severity=severity,
      _f=dict(code=code,family=family,concept=concept,at=at,others=others,what=what,evidence=evidence,severity=severity,input=inp,verdict="confirmed",gap="G-sweep")))

add("a reader's run around a tool operation (writes, report file, keep, read context)",
 ["crates/forge-check/src/exec/action/tool.rs:21","crates/forge-check/src/exec/action/tool.rs:223","crates/forge-check/src/exec/action.rs:204","crates/forge-check/src/exec/action/once.rs:92","crates/forge-tools/src/sdk.rs:73","crates/forge-tools/src/sdk.rs:169","crates/forge-tools/src/sdk.rs:199","crates/forge-tools/src/sdk.rs:206","crates/forge-app/src/audit.rs:196"],
 "[DUP/tool-run] Co-change forge-tools/sdk.rs <-> forge-check/exec/action/once.rs+tool.rs (4-5 commits). The run a reader asks around an operation (placeholders scratch/report, `writes` written per WrittenFrom, `{report}` path by ReportFile, data entry `<data>.<key>`, `keep` codes filter, ReadContext then read::read) is built twice: forge-check for rules, forge-tools/sdk.rs for pack code (write_files, data_entry, kept_codes copied line for line), and a third ReadContext in forge-app/audit.rs. DIFFERENCES: (1) a template naming `{dir}` or `{state_dir}` gets the unit dir / the rule's state dir in a rule run, but is left literal in a pack-code call (sdk.rs never inserts them; template::render keeps unknown placeholders), e.g. tsc `typecheck-incremental` (`--tsBuildInfoFile {state_dir}/tsc.tsbuildinfo`) called through the SDK would pass the literal text; (2) `{report}` is always defined in a rule run (work/report even for report: output) but absent for pack code; (3) WrittenFrom::Blocks is written by rules, refused for pack code; (4) `once` filtering only in rules. Nothing keeps the two placeholder sets aligned.",
 "drift","DUP","tool-run","crates/forge-tools/src/sdk.rs:169",["crates/forge-check/src/exec/action/tool.rs:223","crates/forge-check/src/exec/action.rs:204","crates/forge-check/src/exec/action/once.rs:121","crates/forge-app/src/audit.rs:207"],
 "sdk.rs: let mut placeholders = BTreeMap::from([(\"scratch\".to_owned(), work.display().to_string())]); / tool.rs: (\"dir\".., unit), (\"report\".., report) and if bound.names(\"state_dir\") {...}",
 "a pack-code ToolCall of an op whose template names {state_dir} or {dir} (tsc typecheck-incremental): literal '{state_dir}/tsc.tsbuildinfo' vs the rule's state dir")

add("core note kind and severity as the SDK's (and back)",
 ["crates/forge-sdk/src/action.rs:34","crates/forge-sdk/src/action.rs:502","crates/forge-tools/src/sdk.rs:156","crates/forge-tools/src/sdk.rs:219"],
 "[DUP/sdk] forge-sdk mirrors core NoteKind/Severity and owns the SDK->core conversion (From impls, action.rs:34, 502); the core->SDK direction is a hand match in forge-tools/sdk.rs (sdk_note, and the Severity match at 156). One mapping, two crates; a new NoteKind must be added in both (co-change sdk/action.rs <-> tools/sdk.rs via check/exec).",
 "drift","DUP","sdk","crates/forge-tools/src/sdk.rs:219",["crates/forge-sdk/src/action.rs:502","crates/forge-sdk/src/action.rs:34","crates/forge-tools/src/sdk.rs:156"],
 "fn sdk_note(n: &Note) -> sdk::Note { let kind = match n.kind { NoteKind::MissingTool => sdk::NoteKind::MissingTool, ... } }")

add("a type-service question's waits cut to the time left",
 ["crates/forge-check/src/types.rs:36","crates/forge-services/src/types/running.rs:62","crates/forge-services/src/types/client.rs:185"],
 "[DUP/servers] Co-change forge-check/types.rs <-> forge-services/types/mod.rs (5 commits, J=0.56). `let mut waits = WAITS; waits.question = waits.question.min(left); waits.ping = waits.ping.min(left)` is copied in RunTypes::verdicts and Running::served, and client.types cuts question again. RunTypes wraps Running yet re-derives the client instead of asking Running.",
 "drift","DUP","servers","crates/forge-check/src/types.rs:36",["crates/forge-services/src/types/running.rs:62","crates/forge-services/src/types/client.rs:185"],
 "let mut waits = WAITS;\n waits.question = waits.question.min(left);\n waits.ping = waits.ping.min(left);")

add("where the repository's type service lives (its socket place)",
 ["crates/forge-services/src/serve.rs:83","crates/forge-services/src/types/running.rs:29","crates/forge-app/src/types.rs:17","crates/forge-app/src/servers.rs:117","crates/forge-app/src/pack/judge.rs:90","crates/forge-app/src/hook/runtime/types.rs:44","crates/forge-app/src/report/sources/machine.rs:192"],
 "[DUP/servers] `Place::of(&world.home, root, &ServerName::Types, &world.env.tmpdir())` is recomputed in six places; forge-services already owns it (ServeWorld::place, Running::new). Commit 6780bfd5 (one type service per repository) had to touch app/types.rs, hook/runtime/types.rs, pack/judge.rs, report machine.rs, servers.rs and check/types.rs together: one concept spread across them.",
 "drift","DUP","servers","crates/forge-app/src/hook/runtime/types.rs:44",["crates/forge-services/src/serve.rs:83","crates/forge-services/src/types/running.rs:29","crates/forge-app/src/types.rs:17","crates/forge-app/src/servers.rs:117","crates/forge-app/src/pack/judge.rs:90","crates/forge-app/src/report/sources/machine.rs:192"],
 "let place = Place::of(&world.home, &project.root, &ServerName::Types, &world.env.tmpdir()).ok()?;")

add("starting the type service detached under its start lock",
 ["crates/forge-services/src/start.rs:119","crates/forge-services/src/start.rs:163","crates/forge-app/src/hook/runtime/types.rs:91"],
 "[DR10/servers] Service lifecycle has one owner (Starter::ensure driving Supervisor::drive with the supervision record), but SessionStart's hook::runtime::types::start re-implements it: takes StartLock, spawn_detached `forge serve types`, polls register, never loads or saves the supervision record. DIFFERENCE: when the record says GaveUp or a recent failure is within its retry wait, `forge check` (ensure) refuses with that state, while every SessionStart spawns the server again and the failure/restart counting never sees these starts.",
 "defect","DR10","servers","crates/forge-app/src/hook/runtime/types.rs:91",["crates/forge-services/src/start.rs:119","crates/forge-services/src/start.rs:163"],
 "let lock = StartLock::take(&service.place.lock, until, &HOOK_WAITS).ok();\n if lock.is_some() && service.client.ping().is_err() { let inv = Invocation::new(live.planning.ctx.exe).args(ServerName::Types.serve_args())...; world.proc.spawn_detached(&inv)",
 "type service supervision record in state GaveUp (06.118): forge check reports it gave up and does not start; SessionStart starts `forge serve types` again")

add("a JSON value as a list (null none, one value itself)",
 ["crates/forge-sdk/src/lsp.rs:356","crates/forge-ecosystems/src/lsp.rs:307"],
 "[DUP/ecosystems] Co-change forge-ecosystems/lsp.rs <-> forge-sdk/lsp.rs (5). `as_array` (ecosystems) and `list` (sdk) are the same function; ecosystems already depends on forge_sdk::lsp.",
 "drift","DUP","ecosystems","crates/forge-ecosystems/src/lsp.rs:307",["crates/forge-sdk/src/lsp.rs:356"],
 "pub(crate) fn as_array(v: &Value) -> Vec<Value> { match v { Value::Array(a) => a.clone(), Value::Null => Vec::new(), other => vec![other.clone()] } }")

add("an LSP diagnostic read as position, code and message",
 ["crates/forge-ecosystems/src/lsp.rs:316","crates/forge-tools/src/served.rs:181"],
 "[DUP/servers] Co-change forge-tools/served.rs <-> forge-sdk/types.rs <-> forge-ecosystems/lsp.rs. An LSP diagnostic's line/column (+1), code (string or number) and message are read twice. DIFFERENCE: a multi-line message `a\\nb` reads `a b` in the type service's diagnostics (ecosystems::lsp::diagnostic, used by the hook's type errors) but `a` in a served operation's output (served.rs keeps the first line only); the same server diagnostic reads differently after an edit (hook) and in a rule run.",
 "defect","DUP","servers","crates/forge-tools/src/served.rs:194",["crates/forge-ecosystems/src/lsp.rs:328"],
 "served.rs: d[\"message\"].as_str().unwrap_or_default().lines().next() / lsp.rs: .split('\\n').collect::<Vec<_>>().join(\" \")",
 "a server diagnostic whose message is 'x\\ny': hook type error says 'x y', the served rule finding says 'x'")

add("the byte offset of an LSP position in a text",
 ["crates/forge-ecosystems/src/lsp.rs:213","crates/forge-sdk/src/lsp.rs:254","crates/forge-services/src/types/service/docs.rs:83"],
 "[DUP/servers] Three implementations of (line, UTF-16 character) -> byte offset: ecosystems index_of, the `offset` closure inside forge-sdk lsp::edited, and services docs::offset (which adds the UTF-8 negotiation). They agree today (past last line: end; mid-surrogate: after the char); nothing keeps them so.",
 "drift","DUP","servers","crates/forge-sdk/src/lsp.rs:254",["crates/forge-ecosystems/src/lsp.rs:213","crates/forge-services/src/types/service/docs.rs:83"],
 "let offset = |p: &Value| -> Option<usize> { let line = ...; for c in text[start..end].chars() { ... units = units.saturating_sub(c.len_utf16()); at += c.len_utf8(); } }")

add("a template string that is only one placeholder",
 ["crates/forge-services/src/types/config.rs:230","crates/forge-tools/src/served.rs:250","crates/forge-tools/src/ops.rs:320","crates/forge-tools/src/launch.rs:115"],
 "[DUP/notes-text-output] forge-core::template owns placeholder parsing (parts/placeholders) but `{name}`-only detection is hand-written four times (strip_prefix('{')/strip_suffix('}')). services lone_placeholder and served.rs `lone` agree (no inner braces); ops.rs/launch.rs accept `{a}{b}` as the name `a}{b` (no inner-brace filter).",
 "smell","DUP","notes-text-output","crates/forge-services/src/types/config.rs:230",["crates/forge-tools/src/served.rs:250","crates/forge-tools/src/ops.rs:320","crates/forge-tools/src/launch.rs:115"],
 "s.strip_prefix('{').and_then(|s| s.strip_suffix('}')).filter(|n| !n.contains(['{', '}']))")

add("a JSON template rendered with values",
 ["crates/forge-services/src/types/config.rs:200","crates/forge-tools/src/served.rs:247"],
 "[DUP/notes-text-output] Two walkers fill placeholders in a JSON template (strings rendered, list item that is a lone placeholder expanded). DIFFERENCES: config.rs drops a key whose string names a missing value, served.rs keeps the placeholder text; served.rs turns a lone whole-number value into a JSON number, config.rs keeps a string. Same question (a JSON template filled), two contracts.",
 "smell","DUP","notes-text-output","crates/forge-tools/src/served.rs:247",["crates/forge-services/src/types/config.rs:200"],
 "served.rs: Some(v) => v.parse::<i64>().map_or(Value::String(v), Value::from) / config.rs: _ => { missing.set(true); None } ... (!missing.get()).then_some(...)")

add("the words a value-naming template word gives ({name:flag})",
 ["crates/forge-tools/src/ops.rs:316","crates/forge-tools/src/launch.rs:114"],
 "[DUP/tool-run] Co-change ops.rs <-> served.rs/launch: `{environment.x:--flag}` / provided value words are decided in BoundOp::value_words (rule runs) and launch::flagged (the agent's own calls), each re-checking `name.starts_with(\"environment.\") || spec.provided.contains_key(name)` and building flag+item pairs. Agree today.",
 "drift","DUP","tool-run","crates/forge-tools/src/launch.rs:114",["crates/forge-tools/src/ops.rs:316"],
 "if !name.starts_with(\"environment.\") && !spec.provided.contains_key(name) { return None; }")

add("a message written in its framing (Content-Length or line)",
 ["crates/forge-services/src/rpc.rs:55","crates/forge-services/src/rpc.rs:63","crates/forge-services/src/child.rs:70"],
 "[DUP/servers] Co-change socket.rs <-> types/client.rs <-> connections.rs. rpc::write_frame/write_line and child::Input::send (Framing::Frame/Line) both write `Content-Length: n\\r\\n\\r\\n` frames and JSON lines.",
 "drift","DUP","servers","crates/forge-services/src/child.rs:76",["crates/forge-services/src/rpc.rs:55","crates/forge-services/src/rpc.rs:63"],
 "Framing::Frame => write!(w, \"Content-Length: {}\\r\\n\\r\\n{body}\", body.len()),")

add("serving a connection of JSON-line requests",
 ["crates/forge-services/src/socket.rs:168","crates/forge-services/src/types/service/connections.rs:144"],
 "[DEAD/servers] socket::serve_lines has no caller in the repository (only its definition matches); the type service's connections.rs re-implements the JSON-line serve loop (read_line, skip blank, answer, write_line). Also socket::opened and socket::call_while copy the same connect/timeout/write-line/read-line body.",
 "smell","DEAD","servers","crates/forge-services/src/socket.rs:168",["crates/forge-services/src/types/service/connections.rs:144","crates/forge-services/src/socket.rs:111","crates/forge-services/src/socket.rs:140"],
 "pub fn serve_lines<Q, A>(stream: UnixStream, mut answer: impl FnMut(Q) -> A, unreadable: impl Fn(String) -> A)")

add("what a command does when run with its words",
 ["crates/forge-guard/src/line/call.rs:87","crates/forge-packs/src/model/command.rs:523","crates/forge-app/src/hook/runtime/mod.rs:242"],
 "[INV2/guard-commands] Co-change forge-guard/line/call.rs <-> forge-packs/model/command.rs (3, J=0.75). The guard decides `does` through Call::at (options before the subcommand skipped, `alone`, no fallback to the command's own `does` when it has subcommands); the hook's only_reads (internals refusal, 09.42) asks Command::does_with, which matches the subcommand from the first word. DIFFERENCE: `git -C sub diff <path>` -> Call: subcommand diff, does read; does_with: no subcommand at word 0, model.does None -> not read, so the path is taken as changed (Touch::Changes) by the internals check while `git diff <path>` reads it.",
 "defect","INV2","guard-commands","crates/forge-app/src/hook/runtime/mod.rs:250",["crates/forge-guard/src/line/call.rs:87","crates/forge-packs/src/model/command.rs:523"],
 "models.get(command.name_at(at)).and_then(|m| m.does_with(&args)) == Some(forge_guard::Does::Read)",
 "Bash `git -C . diff .forge/<file>`: classified as a change (Touch::Changes); `git diff .forge/<file>`: a read")

add("a repository-relative path joined under a directory / its directory",
 ["crates/forge-core/src/relpath.rs:84","crates/forge-core/src/relpath.rs:69","crates/forge-model/src/files.rs:220","crates/forge-model/src/files.rs:231","crates/forge-tools/src/config/mod.rs:37","crates/forge-apply/src/setup/mod.rs:103","crates/forge-check/src/catalogue.rs:67"],
 "[DUP/paths-files] Co-change forge-core/glob.rs <-> forge-model/files.rs (3, J=0.5). forge-core::relpath owns join/dir_of; copies in model files.rs (join, dirname), tools config (join), apply setup (join), check catalogue (dir_of). DIFFERENCES: relpath::join(\"a\",\"./b\")=\"a/b\", model join=\"a/./b\"; apply setup join(\"a\",\"\")=\"a/\", others \"a\"; relpath::dir_of(\"a/b/\")=\"a\", catalogue dir_of and model dirname give \"a/b\".",
 "drift","DUP","paths-files","crates/forge-model/src/files.rs:220",["crates/forge-core/src/relpath.rs:84","crates/forge-core/src/relpath.rs:69","crates/forge-tools/src/config/mod.rs:37","crates/forge-apply/src/setup/mod.rs:103","crates/forge-check/src/catalogue.rs:67","crates/forge-model/src/files.rs:231"],
 "forge-apply setup: fn join(dir: &str, rel: &str) -> String { if dir.is_empty() { rel.to_owned() } else { format!(\"{dir}/{rel}\") } }")

add("a glob list with `!` exclusions",
 ["crates/forge-core/src/glob.rs:199","crates/forge-packs/src/load/globs.rs:10","crates/forge-model/src/roles.rs:194","crates/forge-model/src/roles.rs:96","crates/forge-check/src/exec/files/sets.rs:43","crates/forge-model/src/units.rs:278"],
 "[DUP/paths-files] Commit b56aa321 announced 'One polarity glob list (forge_core::glob::Globs)', yet forge-packs load/globs.rs globs_in is a line-for-line copy of Globs::new (split on '!', compile, from_entries), roles.rs re-splits '!' into RolePattern and re-implements include-and-no-exclude matching, sets.rs and units.rs split include/exclude lists again. Co-change core/glob.rs <-> model/roles.rs, model/files.rs, packs values.rs.",
 "drift","DUP","paths-files","crates/forge-packs/src/load/globs.rs:10",["crates/forge-core/src/glob.rs:199","crates/forge-model/src/roles.rs:194","crates/forge-check/src/exec/files/sets.rs:43","crates/forge-model/src/units.rs:278"],
 "fn split(p: &str) -> (Polarity, &str) { match p.strip_prefix('!') { Some(rest) => (Polarity::Exclude, rest), None => (Polarity::Include, p) } }")

add("whether a tool is configured for a unit, as the plan asks",
 ["crates/forge-app/src/wiring.rs:363","crates/forge-app/src/hook/runtime/planning.rs:244"],
 "[DUP/tool-resolution-provision] Co-change hook/runtime/planning.rs <-> forge-model/ports.rs (3). Two ToolsConfigured types implement forge_model::ToolConfigs with the same answers (specs.get(tool).is_none_or(config::configured), is_some_and(project_configures)); the hook's adds recording of answers.",
 "drift","DUP","tool-resolution-provision","crates/forge-app/src/hook/runtime/planning.rs:251",["crates/forge-app/src/wiring.rs:376"],
 "let configured = self.specs.get(tool).is_none_or(|s| forge_tools::config::configured(s, self.root, unit_dir));")

add("the project's catalog, configs, facts and plan loaded",
 ["crates/forge-app/src/project.rs:107","crates/forge-app/src/project.rs:152","crates/forge-app/src/project.rs:209","crates/forge-app/src/project.rs:227","crates/forge-app/src/hook/runtime/planning.rs:71","crates/forge-app/src/hook/runtime/planning.rs:85","crates/forge-app/src/hook/runtime/planning.rs:119","crates/forge-app/src/hook/runtime/planning.rs:131"],
 "[DUP/cli-composition] Co-change forge-app/project.rs <-> forge-model/ports.rs, lib.rs (4). The pipeline's front (Inputs::with_project|bundled_only .trusting_bundled -> Catalog::load; forge.yaml and personal file parsed or default; ls_files TrackedAndUntracked + WorkTree + MemoryFile -> ProjectFacts::gather; Plan::build with ToolsConfigured) is written twice: Loaded (commands) and hook Planning. DIFFERENCES only in error shape (hook keeps the first 3 pack issues).",
 "drift","DUP","cli-composition","crates/forge-app/src/hook/runtime/planning.rs:71",["crates/forge-app/src/project.rs:107","crates/forge-app/src/project.rs:152","crates/forge-app/src/project.rs:209"],
 "let files = RepoFiles::new(paths.clone(), Box::new(WorkTree::new(root))); ... files.with_memory(Box::new(MemoryFile::new(self.world.home.memory_file(&p.repo))))")

add("a pack-test case's project facts",
 ["crates/forge-app/src/pack/policy.rs:131","crates/forge-app/src/pack/catalogue.rs:16"],
 "[DUP/test-harness] Co-change pack/policy.rs <-> forge-model/facts.rs (3). Both write the case files, build RepoFiles over them with WorkTree, and gather ProjectFacts with ProjectConfig::default().",
 "smell","DUP","test-harness","crates/forge-app/src/pack/catalogue.rs:25",["crates/forge-app/src/pack/policy.rs:135"],
 "let repo = RepoFiles::new(paths, Box::new(WorkTree::new(dir)));\n let facts = ProjectFacts::gather(self.catalog, &ProjectConfig::default(), self.code, repo)")

add("the format a data file's name implies",
 ["packs/code/data/config-formats.yaml:3","crates/forge-check/src/exec/keys/tree.rs:102","crates/forge-packs/src/model/values.rs:315","crates/forge-packs/src/load/cond.rs:322","crates/forge-check/src/exec/files/sets.rs:254","crates/forge-sdk/src/action.rs:265"],
 "[DUP/documents-config] Co-change check/exec/keys.rs <-> packs/model/values.rs (3). Rule `keys` read a file's format from pack data (config-formats: *.json and *.json5 -> jsonc); key atoms use DataFormat::from_extension (json strict, json5 none); sets.rs maps json->jsonc by hand; the SDK ConfigPlace reads `.toml` else strict JSON. DIFFERENCES: a `key: {file: tsconfig.json, ...}` atom on a tsconfig.json with comments reads as unparseable while a keys target reads it; a key atom on a .json5 file is refused at load ('format not implied'); ConfigPlace::read on a YAML file with `table` returns None.",
 "defect","DUP","documents-config","crates/forge-packs/src/load/cond.rs:322",["crates/forge-check/src/exec/keys/tree.rs:102","crates/forge-packs/src/model/values.rs:315","crates/forge-check/src/exec/files/sets.rs:255","crates/forge-sdk/src/action.rs:265","packs/code/data/config-formats.yaml:3"],
 "let Some(format) = k.format.or_else(|| DataFormat::from_extension(&file)) else { ... }",
 "condition `key: {file: tsconfig.json, at: compilerOptions.strict}` on a tsconfig.json holding `// comment`: the atom cannot read it; the rule keys target reads it as jsonc")

add("which ignore file a file uses (setup and rule templates)",
 ["crates/forge-apply/src/setup/propose.rs:111","crates/forge-check/src/exec/files/pair.rs:190","packs/docker/setups/dockerignore/setup.yaml:15","packs/docker/rules/dockerignore.yaml:8"],
 "[DUP/apply-writing] Co-change apply/setup/propose.rs <-> packs/load/items/setup.rs, wire/setup.rs. A setup's ignore-file template is filled with str::replace (`{path}`, and `{dir}` = the directory WITH a trailing slash), bypassing forge-core template::fill; a rule's `first` templates use `{file}` and `{dir}` WITHOUT the slash (fill + join). The docker pack states the same lookup twice in the two vocabularies (setup: \"{path}.dockerignore\", \"{dir}.dockerignore\"; rule: \"{file}.dockerignore\", \"{dir}/.dockerignore\").",
 "drift","DUP","apply-writing","crates/forge-apply/src/setup/propose.rs:117",["crates/forge-check/src/exec/files/pair.rs:190","packs/docker/setups/dockerignore/setup.yaml:15","packs/docker/rules/dockerignore.yaml:8"],
 "let dir = path.rsplit_once('/').map_or(String::new(), |(d, _)| format!(\"{d}/\"));\n first(e.file.iter().map(|t| t.replace(\"{path}\", path).replace(\"{dir}\", &dir)).collect())")

add("whether a unit publishes a Python library",
 ["crates/forge-model/src/facts.rs:279","packs/python/ecosystem.yaml:100","crates/forge-extensions/src/python/condor.rs:334"],
 "[INV2/ecosystems] Co-change python/condor.rs <-> sdk/action.rs, check/exec/action.rs (4). The library decision is owned by ProjectFacts::library over the ecosystem's `libraries` condition (pack data); condor's library()/publishes() re-derives it from pyproject.toml (the request carries no library fact). DIFFERENCES: the ecosystem excludes a unit with `**/manage.py` anywhere, condor only manage.py at the unit's top; the ecosystem accepts `published: pypi` (CI that uploads) without classifiers, condor requires non-empty classifiers.",
 "defect","INV2","ecosystems","crates/forge-extensions/src/python/condor.rs:341",["crates/forge-model/src/facts.rs:279","packs/python/ecosystem.yaml:100"],
 "let public = !classifiers.is_empty() && !classifiers.iter().any(|c| c.starts_with(\"Private ::\"));\n built && !scripts && public",
 "pyproject with name + build-system, no classifiers, and a CI workflow publishing to PyPI: `library: pypi` holds for conditions, condor treats the unit as an application and reports its unused public functions as dead code")

add("why an item is inactive, as text",
 ["crates/forge-app/src/pack/judge.rs:36","crates/forge-app/src/report/sources/rules.rs:238","crates/forge-app/src/report/sources/machine.rs:95"],
 "[DR2/report-status] Co-change pack/judge.rs <-> forge-model/plan.rs (4). Inactivity is rendered three times with different words; judge.rs renders Inactivity::Condition (the item's own `when`, plan.rs:52) as \"its pack's condition holds in no unit\" - wrong; the report says the failing branch via `because`. PackInactive: \"its pack p is not active\" vs \"pack p is not active\"; Replaced: \"items replacing it cover every unit\" vs \"replaced by X\".",
 "defect","DR2","report-status","crates/forge-app/src/pack/judge.rs:43",["crates/forge-app/src/report/sources/rules.rs:240","crates/forge-app/src/report/sources/machine.rs:97","crates/forge-model/src/plan.rs:52"],
 "Placement::Inactive(Inactivity::Condition(_)) => Some(\"its pack's condition holds in no unit\".to_owned()),",
 "a rule with its own `when:` false in a pack-test case: `forge pack test` blames the pack's condition")

add("whether a file is one a server watches (serve.types.watch)",
 ["crates/forge-services/src/types/service/mod.rs:411","crates/forge-tools/src/served.rs:51","crates/forge-check/src/run/base.rs:201"],
 "[DUP/servers] Co-change check/run/base.rs <-> tools/served.rs (4, J=0.5). The model says `watch` empty means any extension (tool_serve.rs:195, services config.rs:52), and the service honours it; served.rs and base.rs re-derive it as `watch.iter().any(...)`, so an empty watch matches nothing. DIFFERENCE for a tool file whose serve.types has no `watch`: the service re-sends every changed file, but a served operation drops every overlay/copy and refuses a stdin op (the command line runs instead), and base.rs `shown` treats added/deleted files as showable.",
 "defect","DUP","servers","crates/forge-tools/src/served.rs:51",["crates/forge-check/src/run/base.rs:201","crates/forge-services/src/types/service/mod.rs:411"],
 "let watched = |p: &str| Path::new(p).extension().and_then(|e| e.to_str()).is_some_and(|e| types.watch.iter().any(|w| w == e));",
 "a tool with serve.types and a served op but no `watch`: service watches all files; served.rs shows the server none of the reader's copies")

add("a path a tool printed, as the repository's",
 ["crates/forge-tools/src/read/mod.rs:240","crates/forge-check/src/exec/action.rs:179"],
 "[DUP/tool-run] 06.77/08.25 decided twice: readers map paths through ReadContext::repo_path (strips copies, scratch and root, each also canonicalised), plain diagnostics and pack-code candidates through forge-check action::repo_path (strip_prefix of exec.root/exec.repo only). DIFFERENCE: an absolute path printed in canonical form (/private/var/... for a repository at /var/...) or under a reader copy becomes repository-relative through a reader, stays absolute as a plain diagnostic.",
 "drift","DUP","tool-run","crates/forge-check/src/exec/action.rs:179",["crates/forge-tools/src/read/mod.rs:240"],
 "for root in [exec.root, exec.repo] { if let Ok(rel) = p.strip_prefix(root) { return rel.to_string_lossy().into_owned(); } } return path.to_owned();")

add("the slot a tool's type service is asked by",
 ["crates/forge-packs/src/model/support.rs:474","crates/forge-app/src/hook/runtime/types.rs:131","crates/forge-check/src/run/jobs.rs:157"],
 "[DUP/servers] Co-change servers.rs <-> plan.rs <-> services config. The service keys its languages by Tool::server_slot (the language for a tool with type-service code, the tool id otherwise) and answers Types/Diagnostics by that slot (host.rs:225, mod.rs:193); the hook (service_language) and ast-grep `where` jobs re-derive `serve.types.language`. They agree for coded servers; for a code-less one the slot is the tool id while they ask by language.",
 "drift","DUP","servers","crates/forge-app/src/hook/runtime/types.rs:131",["crates/forge-packs/src/model/support.rs:474","crates/forge-check/src/run/jobs.rs:157"],
 "Some(catalog.tool(tool)?.serve.as_ref()?.types.as_ref()?.language.clone())")

add("findings and their attribution keys dropped in step",
 ["crates/forge-check/src/exec/action.rs:158","crates/forge-check/src/exec/action/tool.rs:152"],
 "[DUP/tool-run] Retaining findings and Keyed.keys by one boolean mask (with the iterator trick) is written twice in forge-check; a third place dropping findings would have to remember the keys.",
 "smell","DUP","tool-run","crates/forge-check/src/exec/action/tool.rs:152",["crates/forge-check/src/exec/action.rs:158"],
 "let mut it = keep.iter(); r.findings.retain(|_| *it.next().unwrap_or(&false)); if let Some(k) = r.keyed.as_mut() { let mut it = keep.iter(); k.keys.retain(...) }")

out=dict(modality="co-change: git log --name-only over the last 400 commits; cross-module file pairs co-changing >=3 times (and count-2 pairs for the remaining crates), read and confirmed, starting from forge-tools",
  method="r22w/cc.py over r22w/log.txt -> pairs_exist.tsv (342 pairs with existing files); every cross-crate cluster read",
  candidates=[{k:v for k,v in c.items() if k!='_f'} for c in C],
  findings=[c['_f'] for c in C])
json.dump(out,open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/sweep-r2-2.json','w'),indent=1)
print(len(C))
