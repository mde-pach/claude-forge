import json
A="crates/forge-app/src/"
PL="crates/forge-app/src/hook/runtime/planning.rs"
X=[]
def f(code,fam,concept,at,others,what,evidence,sev,inp=""):
    X.append({"code":code,"family":fam,"concept":concept,"at":at,"others":others,"what":what,"evidence":evidence,"severity":sev,"input":inp})

f("DUP","hooks-session","export lines of an activated environment",A+"activate.rs:38",[A+"activate.rs:160"],
 "Activated::exports writes the environment's bin dir unquoted into PATH; activate::lines quotes the same value. Used by SessionStart when no CLAUDE_ENV_FILE is given (hook/decide/mod.rs:127).",
 "format!(\"export PATH={}:$PATH\", self.bin.display())  vs  format!(\"export PATH={}\", quoted(Path::new(&dirs.join(\":\"))))","defect",
 "repository at '/Users/me/My Projects/app' with .venv: export line becomes `export PATH=/Users/me/My Projects/app/.venv/bin:$PATH` -> PATH=/Users/me/My and an invalid identifier error")
f("DUP","other","shell quoting of a word",A+"activate.rs:171",[A+"exec.rs:93",A+"servers.rs:441","crates/forge-core/src/shell.rs:4"],
 "Three local shell quoters beside forge_core::shell::quote. activate/exec always single-quote; servers::shell_word's safe set lacks '%'.",
 "fn quoted(path: &Path) -> String { format!(\"'{}'\", ...replace('\\'', r\"'\\''\")) }; let quoted = |s: &str| format!(\"'{}'\", s.replace(...)); fn shell_word(w: &str)","drift",
 "word '50%': core -> 50%, shell_word -> '50%' (both valid shell; answers differ)")
f("DUP","tool-resolution-provision","first version number in a text",A+"apply/ask.rs:23",["crates/forge-tools/src/versions.rs:150","crates/forge-core/src/version.rs:33"],
 "first_version re-decides 'version in a tool's output' and needs three parts, while version_in/Version::coerce accept x.y.",
 "(parts.len() >= 3 && parts[..3].iter().all(|p| !p.is_empty()))","defect",
 "`claude --version` printing '2.1 (Claude Code)' -> None -> apply fails with 'Claude Code not found' though it is installed")
f("DUP","paths-files","first executable on PATH",A+"apply/ask.rs:40",["crates/forge-core/src/world/env.rs:128",A+"exec.rs:112"],
 "claude_code_refusal walks PATH itself with is_file instead of Env::find_executable (which requires an execute bit).",
 "world.env.path_dirs().into_iter().map(|d| d.join(\"claude\")).find(|p| p.is_file())","defect",
 "a non-executable file named 'claude' earlier on PATH than the real one -> run fails -> 'Claude Code not found'")
f("DOC","apply-writing","whether this Claude Code is new enough",A+"apply/ask.rs:41",[],
 "Comment says 12.6 refuses a missing claude, code accepts it; a claude present with unreadable version is refused as 'not found'; an unparsable CLAUDE_CODE_MIN accepts everything.",
 "// No `claude` on the search path: 12.6 refuses it, but nothing to compare here yet ... return Ok(());  let Ok(minimum) = Version::parse(CLAUDE_CODE_MIN) else { return Ok(()); }","defect",
 "PATH without claude: forge apply proceeds; claude whose --version exits non-zero: refused with 'Claude Code not found'")
f("INV7","hooks-session","whether this Claude Code is new enough",A+"apply/ask.rs:40",[A+"host/mod.rs"],
 "Claude Code's executable name and version output are known outside the host module.","d.join(\"claude\") ... .arg(\"--version\")","smell")
f("INV6","apply-writing","decisions recorded into a file",A+"forge_yaml.rs:138",[A+"apply/mod.rs:176","crates/forge-apply/src/write.rs","crates/forge-core/src/fs.rs:29"],
 "Apply writes forge.yaml and the personal file with std::fs::write, outside the ChangeSet, without Ownership or atomic write.",
 "std::fs::write(path, text).map_err(|e| AppError::io(path, e))?;","drift")
f("DUP","documents-config","decisions added to forge.yaml",A+"forge_yaml.rs:54",["crates/forge-app/src/pack/project.rs:21"],
 "Two editors of forge.yaml's decisions: a text line editor here and a JSON-value editor for pack test case projects; both carry the 'decisions' key and 'project' value literals.",
 "const DECISIONS: &str = \"decisions\"; ... decisions.entry(rule.id.to_string()).or_insert_with(|| json!(\"project\"));","drift")
f("SIZE","documents-config","decisions added to forge.yaml text",A+"forge_yaml.rs:54",[],"69-line hand-written YAML block editor with nested loops and index arithmetic.","while end < all.len() { ... } ... while out.get(first + 1).is_some_and(...)","smell")
f("DUP","apply-writing","active rules and policies new since the last apply",A+"apply/ask.rs:119",[A+"apply/tour.rs:58"],
 "review_new_rules and rules_stage each decide 'new since the last apply' (recorded non-empty, id absent, decided by its pack).",
 "!recorded.contains_key(id.as_str()) ... ProjectSays::Project(Decidable::Pack(p))  vs  recorded.is_some_and(|r| !r.contains_key(id.as_str())) && matches!(by(says), Some(Decidable::Pack(_)))","drift")
f("DUP","packs-loading-model","pack and every pack enclosing it",A+"apply/tour.rs:40",["crates/forge-core/src/ids.rs:248","crates/forge-core/src/ids.rs:242",A+"apply/tour.rs:85"],
 "Pack ancestry and parent re-derived by rsplit_once('/') on strings instead of PackId::ancestors/parent.","while let Some((parent, _)) = at.rsplit_once('/') ; id.rsplit_once('/').and_then(|(p, _)| index.get(p))","smell")
f("DUP","packs-loading-model","last segment of an id",A+"apply/tour.rs:158",["crates/forge-core/src/ids.rs:202"],"Setup id's last segment computed by rsplit('/') instead of the id's last().","setup.as_str().rsplit('/').next().unwrap_or(setup.as_str())","smell")
f("LIT","cli-composition","program name",A+"servers.rs:413",[A+"catalogue.rs:158",A+"apply/tour.rs:151",A+"apply/tour.rs:155",A+"apply/round.rs:87",A+"self_update.rs:78",A+"self_update.rs:89","crates/forge-core/src/lib.rs:38"],
 "'claude-forge' written as a literal in seven messages/commands while forge_core::PROGRAM owns it; other messages say 'forge' (ask.rs:154 'forge check --all', apply/mod.rs:148 'forge status').",
 "\"command -v claude-forge >/dev/null 2>&1 && exec claude-forge serve mcp {server}; ...\"","drift")
f("DUP","units-placement","unit holding a path",A+"exec.rs:81",["crates/forge-tools/src/launch.rs:172","crates/forge-model/src/units.rs:119","crates/forge-model/src/units.rs:133"],
 "exec::make finds 'the unit holding rel' with Units::owning, which is exact-dir-else-root; Launches::unit_of and Units::of_path give the deepest containing unit. The kept launch is then stored under the root key while the lookup uses the unit's key.",
 "let dir = units.get(units.owning(rel)).dir().to_owned();  vs  kept.unit_of(&rel)","defect",
 "agent runs `ruff check` from pkg/a/src where pkg/a is a unit: the tool resolves at the root (not pkg/a), and every later call re-plans because key (tool,'pkg/a') is never stored")
f("DUP","units-placement","unit at a directory",A+"wiring.rs:233",["crates/forge-model/src/units.rs:133",A+"catalogue.rs:47"],
 "FactsUnits::at re-decides Units::owning (exact dir else root) and silently falls back to the root; a third answer (of_path) is used by catalogues.",
 "self.units.iter().find(|u| u.dir == dir).unwrap_or(&self.units[0])","drift","")
f("DUP","sdk","request to pack code about its unit",A+"pipeline.rs:313",["crates/forge-check/src/exec/action/code.rs:115","crates/forge-sdk/src/action.rs:295"],
 "Setup extension requests pass role files repository-relative; UnitRequest's contract and forge-check's builder give them unit-relative.",
 "let files: Vec<String> = facts.role_files_in(role, id).map(str::to_owned).collect();  vs  fs.iter().map(|f| unit.relative(f))","defect",
 "setup action code declaring role 'settings' in unit pkg/a: gets 'pkg/a/app/settings.py' where a check action gets 'app/settings.py'; UnitRequest::unit_dir().join(file) points at pkg/a/pkg/a/...")
f("DUP","sdk","request to pack code about its unit",A+"pipeline.rs:299",["crates/forge-check/src/exec/action/code.rs:148","crates/forge-check/src/run/unit_data.rs:49","crates/forge-check/src/run/unit_data.rs:68","crates/forge-check/src/run/plan.rs:63"],
 "UnitRequest is built twice (setup extension here, check actions in forge-check): dependencies, known facts, active packs, config places are copied; active_rules differs (here every placed rule, there only ungated ones).",
 "self.plan.rules().filter(|r| r.units.iter().any(|u| u.unit == id))  vs  if gate.is_none() { active.entry(ru.unit).or_default().insert(...) }","drift",
 "a rule placed in the unit with a run-time gate that does not hold: listed active to setup code, not to check code")
f("SIZE","sdk","request to a setup action's code",A+"pipeline.rs:299",[],"69-line builder.","fn extension(&self, code: &CodeRef<kind::SetupAction>, unit: &str, value: &Value) -> SetupResponse {","smell")
f("DUP","sdk","data a code entry declares",A+"wiring.rs:36",["crates/forge-check/src/exec/action/code.rs:106"],"Declared data map built in two crates.","data.insert(n.as_str().to_owned(), Value::Object(d.entries.clone().into_iter().collect()));","drift")
f("DUP","project-facts","whether a unit declares a package",A+"wiring.rs:263",["crates/forge-model/src/facts.rs:267",A+"pipeline.rs:273",A+"environments.rs:199",A+"servers.rs:377","crates/forge-model/src/plan.rs:922"],
 "deps(u).of(eco).contains_key(normalise(eco,name)) is written five times; wiring::declared also looks at the project root unit, missing_packages does not.",
 "let units = [unit, facts.units().get(unit).project_root()];  vs  deps.all().any(|(eco, d)| d.contains_key(&facts.normalise(eco, &p.name)))","drift",
 "workspace member pkg/a whose project root declares ruff: tool counts as declared in pkg/a, yet a setup's missing_packages lists ruff as missing there")
f("DUP","tool-resolution-provision","version of an installed package from its manifest",A+"wiring.rs:122",[A+"servers.rs:372"],
 "Two readers of the installed manifest's version: wiring parses strictly, servers coerces.",
 "return Version::parse(&v).ok();  vs  .and_then(|v| Version::coerce(&v))","defect",
 "tool installed as a Python dist with 'Version: 0.6.0.post1' (or npm '2.0'): manifest_version -> None (06.15 version unknown), servers::installed -> 0.6.0")
f("DUP","state-cache","identity of a file",A+"environments.rs:300",["crates/forge-tools/src/launch.rs:126","crates/forge-tools/src/versions.rs:26","crates/forge-model/src/ports.rs:56","crates/forge-services/src/socket.rs:45"],
 "Ask-input identity uses size and whole-second mtime; launch::identities adds nanoseconds; forge-model's Identity adds inode/ctime.",
 "format!(\"{}:{}\", m.size(), m.mtime())  vs  format!(\"{}:{}:{}.{}\", p.display(), m.size(), m.mtime(), m.mtime_nsec())","drift",
 "uv.lock rewritten twice within one second with the same size: the manager's earlier answer is kept")
f("DUP","capabilities","active items and their short names",A+"catalogue.rs:18",["crates/forge-capabilities/src/gates.rs:40"],
 "catalogue::active copies Capabilities::gather's filter and unique-last-segment naming; gather sorts by pack id, active keeps plan order though its doc says 'by id'.",
 "let unique = cats.iter().filter(|o| o.id.last() == c.id.last()).count() == 1;","drift")
f("DUP","capabilities","catalogue reading place",A+"capability.rs:61",["crates/forge-app/src/report/sources/machine.rs:27","crates/forge-app/src/hook/runtime/catalogues.rs:25"],
 "Here::active_in + Here{...} + fs read closure assembled by hand in three places.","let read = |p: &str| std::fs::read_to_string(root.join(p)).ok(); let active = catalogue::Here::active_in(&plan, cat.catalogue);","smell")
f("DUP","packs-loading-model","loading a level (catalog, configs, decisions, facts, plan)",A+"project.rs:108",[PL+":71",PL+":85",PL+":108",PL+":119",PL+":142",PL+":244","crates/forge-app/src/pack/mod.rs:30","crates/forge-cli/src/internal.rs:46"],
 "The level pipeline exists twice (Loaded for commands, Planning for hooks) plus catalog loading in pack and in forge-cli; wiring::ToolsConfigured and hook's ToolsConfigured are two structs; pack-load errors are rendered differently.",
 "Catalog::load(&inputs, &ctx.inventory()).map_err(|issues| AppError::Packs(issues.into_vec()))  vs  HookError::Packs(issues.errors().take(3)...join(\"; \"))","drift",
 "a project with 5 pack load issues: `forge check` shows 5, a hook shows 3")
f("DUP","git-change-turn","repository the working directory is in",A+"project.rs:55",["crates/forge-app/src/hook/scope.rs:106","crates/forge-launcher/src/lib.rs:72"],
 "Command root: CLAUDE_PROJECT_DIR before cwd, git toplevel; hook root: envelope cwd before CLAUDE_PROJECT_DIR, canonicalized, nearest project under the toplevel.",
 "world.env.claude_project_dir().or_else(|| world.env.cwd()...)  vs  cwd.or_else(|| world.env.claude_project_dir())","drift",
 "agent cds into a nested git repository: hooks scope it, `forge exec`/`forge activate` still resolve the outer CLAUDE_PROJECT_DIR repository")
f("DR9","hooks-session","key of the session plan",A+"exec.rs:67",["crates/forge-app/src/hook/cache.rs:406","crates/forge-app/src/hook/cache.rs:413"],
 "A second reader of the hook's plan cache file: re-derives 'project.json' and reads 'key' from untyped JSON.","world.home.plan_cache_dir(Some(repo)).join(\"project.json\") ... plan.get(\"key\")","drift")
f("DUP","state-cache","answer kept per session plan",A+"activate.rs:109",[A+"exec.rs:44"],
 "activation.json and launch.json: two hand-rolled 'kept while the plan key and identities hold' stores, file names as literals in each.",
 "world.home.repo_state_dir(&repo).join(\"activation.json\")  /  .join(\"launch.json\")","smell")
f("DUP","paths-files","whether a path is an executable file",A+"exec.rs:123",["crates/forge-core/src/fs.rs:58"],"Identical copy.","std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)","drift")
f("DUP","paths-files","PATH without Forge's launchers",A+"exec.rs:118",[A+"wiring.rs:300","crates/forge-core/src/world/env.rs:128"],"Launcher filtering of PATH and executable lookup decided twice.","!d.starts_with(&launchers)","smell")
f("DUP","tool-run","launcher script",A+"exec.rs:92",["crates/forge-check/src/exec/shell.rs:243"],"Two writers of 'sh script that execs a command' with different quoting and write paths.","\"#!/bin/sh\\n# Forge's launcher ... exec {} exec {} {} \\\"$@\\\"\\n\"","smell")
f("DR5","other","this machine's OS as policies name it",A+"pipeline.rs:111",[A+"environments.rs:335"],"Any non-Darwin or unknown platform becomes Linux; environments decides macOS by cfg! instead.","_ => Os::Linux,","smell","Platform::current() == None: Linux os_notes shown")
f("INV7","hooks-session","plugins the person's user settings enable",A+"pipeline.rs:144",["crates/forge-apply/src/place.rs:215"],"Claude Code's user settings file and its enabledPlugins key are read outside the host module; parse errors give no plugins.","std::fs::read_to_string(claude.join(\"settings.json\")) ... get(\"enabledPlugins\")","smell")
f("INV7","servers","an MCP server's .mcp.json entry",A+"servers.rs:416",[],"Claude Code's .mcp.json entry shape is written outside the host module.","serde_json::json!({\"command\": \"sh\", \"args\": [\"-c\", command], \"alwaysLoad\": true})","smell")
f("LIT","apply-writing","this machine's other records",A+"remove.rs:40",["crates/forge-core/src/world/home.rs:250"],"Machine record file name re-derived instead of Home::machine_record; a fake '/' root stands in for the project.","let record = d.path().join(\"record.toml\"); ... Bases::project(PathBuf::from(\"/\"), ...)","drift")
f("DOC","cli-composition","a use case's output and ending",A+"activate.rs:124",[A+"lib.rs:3",A+"exec.rs:25"],"lib.rs: a use case returns Exit/AppError and prints only through port::Out; activate writes std::io::stdout directly and returns u8, exec returns raw 126/127; the lib table lists neither command.",
 "let _ = writeln!(std::io::stdout().lock(), \"{}\", lines.join(\"\\n\"));","smell")
f("VIS","units-placement","units as forge-tools sees them",A+"wiring.rs:132",[A+"lib.rs:48",A+"wiring.rs:77",A+"wiring.rs:232",A+"wiring.rs:364",A+"wiring.rs:371"],"pub mod wiring with pub FactsUnit, FactsUnits, FactsUnits::at, ToolsConfigured(::new): no use outside forge-app; module doc claims forge-cli hands FactsUnits to the session.","pub struct FactsUnits {","smell")
f("VIS","guard-commands","pub items used only in the crate",A+"check.rs:56",[A+"project.rs:38",A+"project.rs:46",A+"project.rs:63",A+"project.rs:22",A+"project.rs:24",A+"exit.rs:34"],"agent_may_run, Target::level/settings, claude_dir, PROJECT_FILE, PERSONAL_FILE, Exit::no_when are pub but used only inside forge-app.","pub fn agent_may_run<S: AsRef<str>>(words: &[S]) -> bool","smell")
f("DEAD","cli-composition","no terminal",A+"port.rs:187",[A+"port.rs:204"],"NoTerminal and NoTour are never constructed (forge-cli's Console covers the absent terminal).","pub struct NoTerminal;","smell")
f("DOC","tool-resolution-provision","tool table of active enforcements",A+"pipeline.rs:213",[],"Doc says capability tools are resolved at the root; the body resolves rules' enforcement tools only.","/// ... and of every tool an active capability needs, at the root.","smell")
f("DR7","report-status","notes not covered",A+"check.rs:391",["crates/forge-core/src/output.rs"],"The full report classifies notes by an inline NoteKind list.","let uncovered = [NoteKind::MissingTool, NoteKind::NotEnforced, NoteKind::ForgeFailure];","smell")
f("DUP","report-status","exit code of a run status",A+"check.rs:118",["crates/forge-check/src/policy.rs:175",A+"check.rs:433","crates/forge-check/src/policy.rs:160"],
 "check re-maps RunStatus to Exit and json_report re-names statuses; RunStatus::exit_code and its serde names own both. JSON says 'pass' for AdviceOnly while the type serializes 'advice-only'.",
 "RunStatus::Pass | RunStatus::AdviceOnly => Exit::Done ... RunStatus::Pass | RunStatus::AdviceOnly => \"pass\"","drift")
f("DUP","notes-text-output","note line with its next step",A+"check.rs:291",[A+"check.rs:397",A+"port.rs:26","crates/forge-app/src/report/text.rs:224","crates/forge-app/src/hook/decide/events.rs:99",A+"remove.rs:92"],
 "Five renderings of 'a note and its next step' with different indents; remove writes a 'note: ' prefix by hand.",
 "format!(\"{n}\\n    {step}\")  vs  self.tell(&format!(\"  {step}\"))  vs  format!(\"{n}\\n{step}\")","drift")
f("DUP","documents-config","double-quoted string of a text",A+"check.rs:427",[A+"forge_yaml.rs:39",A+"servers.rs:422"],"serde_json quoting used for YAML/JSON strings three times with different error fallbacks.","serde_json::to_string(s).unwrap_or_default()  vs  .unwrap_or_else(|_| \"\\\"\\\"\".to_owned())","smell")
f("DUP","documents-config","filling {name} placeholders",A+"audit.rs:299",[A+"servers.rs:405",A+"servers.rs:435",A+"environments.rs:340","crates/forge-core/src/template.rs:83"],
 "Placeholders filled by chained str::replace, which re-reads filled values; forge_core::template::fill fills once.","let fill = |s: &str| s.replace(\"{stem}\", &stem).replace(\"{file}\", &shown);","drift",
 "audit config example file '{file}.cfg' with stem holding '{file}' (or an MCP {package} value containing '{version}'): the value is filled again")
f("DUP","paths-files","repository-relative form of a path",A+"capability.rs:15",[A+"exec.rs:51",A+"pipeline.rs:137",A+"activate.rs:56","crates/forge-core/src/relpath.rs:7"],
 "Four local strip_prefix conversions beside relpath::relative_to; reach_dir canonicalizes, the others compare lexically.","let rel = cwd.strip_prefix(&root).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();","drift",
 "cwd reached through a symlink (/tmp -> /private/tmp on macOS) while git's toplevel is the real path: exec's rel is '' (root unit), `forge use` finds the right dir")
f("DUP","paths-files","directories up to the root",A+"servers.rs:335",["crates/forge-core/src/relpath.rs:74",A+"environments.rs:272",A+"environments.rs:79",A+"environments.rs:166"],"ProjectServers::up is relpath::ancestors; environments walks paths and unit parents twice by hand.","std::iter::successors(Some(dir), |d| d.rsplit_once('/').map(|(head, _)| head))","smell")
f("DUP","paths-files","repository path of a unit-relative path",A+"pipeline.rs:292",[A+"servers.rs:320",A+"audit.rs:148",A+"audit.rs:231",A+"pipeline.rs:205","crates/forge-core/src/relpath.rs:84","crates/forge-model/src/units.rs:84"],"if unit.is_empty() {f} else {unit/f} written by hand five times.","if unit.is_empty() { f.to_owned() } else { format!(\"{unit}/{f}\") }","smell")
f("LIT","tool-resolution-provision","package directories of an environment",A+"environments.rs:189",[A+"servers.rs:352","crates/forge-ecosystems/src/python/probe.rs:46"],"Probe values are a string map; 'packages' is a literal key shared by producer and two consumers.","probed.values.get(\"packages\")","smell")
f("DR1","servers","languages of an MCP server that hold here",A+"servers.rs:240",[A+"servers.rs:244",A+"servers.rs:280",A+"servers.rs:330"],"Pack ids, globs, tool ids and ecosystem ids from pack data parsed at use with errors dropped instead of at load.","lang.pack.as_deref().and_then(|p| PackId::parse(p).ok()) ... Glob::new(g, Dialect::FILES).is_ok_and(...)","smell")
f("ERR","tool-run","whether expected codes are on in effective config",A+"audit.rs:241",[A+"audit.rs:250"],"A failed write or a run that did not run returns None, which judge reads as 'no effective check' (doc: only when the tool file gives none).","std::fs::write(&empty, \"\").ok()?; ... let OpOutcome::Ran(out) = outcome else { return None; };","smell")
f("ERR","tool-run","writing one audit file",A+"audit.rs:318",[],"Audit case files that cannot be written are skipped silently; the tool then runs on a missing file.","let _ = std::fs::create_dir_all(dir); if std::fs::write(at, content).is_ok() {","smell")
f("ERR","hooks-session","environments found now",A+"activate.rs:132",[],"A load or plan error becomes an empty activation that is cached under the plan key, so later calls give nothing until the plan key changes.","Loaded::load(...).ok().and_then(...) ... let _ = write_json(&file, &found);","drift","forge.yaml invalid at the first `forge activate` of a plan: no environment activated until the hooks replan")
f("DR4","apply-writing","booleans for meaning in apply",A+"apply/mod.rs:171",[A+"apply/round.rs:25",A+"apply/round.rs:122",A+"check.rs:328"],"personal_too, unanswered, yes_accepts and Tally::add(blocking) carry meaning as bools.","personal_too: bool,","smell")
f("DR5","apply-writing","catch-all arms",A+"apply/round.rs:98",[A+"apply/ask.rs:133",A+"apply/round.rs:60",A+"writing.rs:53",A+"environments.rs:156",A+"wiring.rs:257",A+"exit.rs:108",A+"apply/tour.rs:108",A+"apply/tour.rs:198",A+"servers.rs:319"],"Catch-all arms over Consent, ProjectSays, Reply, FactValue, SubstituteWhen, AppError, Decidable, Proposal, RoleAnchor.","_ => true,","smell")
f("INV2","documents-config","whether a setup is decided off",A+"project.rs:242",["crates/forge-model/src/plan.rs:464"],"Reads raw forge.yaml decisions for a setup instead of the plan's binding of it.","matches!(self.config.decisions.get(&id), Some(forge_packs::model::project::Decision::Off(_)))","drift")
f("INV2","tool-resolution-provision","network policy of a command",A+"exec.rs:78",[A+"status.rs:29","crates/forge-app/src/hook/runtime/checks.rs:53",A+"activate.rs:133"],"Each command picks its NetPolicy inline; forge exec (run on the agent's every call) uses Allowed while other hot-path commands are cache-only; hook repeats the READ_ONLY value as a literal.","crate::check::checking(ctx, &loaded, NetPolicy::Allowed, |c| {","drift","agent calls a launched tool whose pin is missing: `forge exec` may download inside the agent's command")
f("LIT","tool-resolution-provision","bare numbers and durations",A+"environments.rs:29",[A+"audit.rs:215",A+"exec.rs:30",A+"exec.rs:36",A+"exec.rs:105",A+"self_update.rs:16"],"ASK_LIMIT 20s outside the policy tables; exit -1, 127, 126, mode 0o755, LATEST_LIMIT inline.","const ASK_LIMIT: Duration = Duration::from_secs(20);","smell")
f("INV4","tool-resolution-provision","dev package of a tool",A+"pipeline.rs:281",[],"An ecosystem's version-constraint syntax ('>=') is written in engine code.","spec.oldest().map(|v| format!(\">={v}\"))","smell")
f("DUP","tool-run","audit test file names and places",A+"audit.rs:148",[A+"audit.rs:231",A+"audit.rs:151",A+"audit.rs:233",A+"audit.rs:160",A+"audit.rs:234"],"runs and effective compute cwd, the language example extension and the forge_audit_{pid}_{n} name twice.","let name = format!(\"forge_audit_{}_{}{ext}\", std::process::id(), ...)","smell")
f("DUP","tool-run","tool operation outcome as a result",A+"pipeline.rs:257",[A+"audit.rs:198","crates/forge-check/src/exec/action/once.rs:86","crates/forge-tools/src/sdk.rs:119"],"OpOutcome mapped to a status/error in four places.","OpOutcome::Usage(u) => Err(u.to_string()), OpOutcome::Failed(f) => Err(f.to_string()), OpOutcome::Unserved(why) => Err(why),","smell")
f("DUP","apply-writing","asking a yes/no at the terminal",A+"writing.rs:31",[A+"apply/round.rs:122",A+"apply/mod.rs:96"],"confirm and propose each split Attended/Absent and yes; 'cancelled; nothing written' literal twice.","ctx.out.tell(\"cancelled; nothing written\");","smell")
f("DUP","apply-writing","a level's bases and repository id",A+"project.rs:68",[A+"project.rs:131",A+"project.rs:161"],"places rebuilds what Loaded::load/project build.","Bases::project(root, claude, world.home.machine_record(&repo))","smell")
f("DUP","notes-text-output","notes of a level shown to the person",A+"apply/mod.rs:233",[A+"status.rs:44"],"apply and status assemble the person's notes separately: apply drops the launcher note and unknown-id notes, status takes hook notes by its own mode.","for n in NoteStore::of(&ctx.world.home, Some(&a.loaded.repo)).take() {","drift")
f("SIZE","apply-writing","one apply round",A+"apply/round.rs:236",[A+"apply/mod.rs:54",A+"apply/round.rs:174",A+"apply/tour.rs:52",A+"audit.rs:136",A+"check.rs:72",A+"analysis.rs:64"],"round 85 lines, apply 62, setups 53, rules_stage 65, Auditor::runs 52, check 50, analyse 54.","pub(super) fn round(","smell")
f("ERR","other","install method of this Forge",A+"self_update.rs:28",[A+"apply/ask.rs:65"],"Unreadable install.toml becomes 'built from source'; an unreadable forge.lock is treated as unpinned by --upgrade.","let text = std::fs::read_to_string(marker).ok()?;","smell")
f("DR7","conditions-plan","whether a run-time condition holds in a unit",A+"wiring.rs:108",[A+"wiring.rs:259"],"Conditions are keyed by their Debug text; one not precomputed answers false silently.","self.holds.get(&format!(\"{when:?}\")).copied().unwrap_or(false)","smell")
f("INV3","tool-run","process id",A+"audit.rs:160",[A+"check.rs:97"],"std::process::id read in use-case code for file and holder names, outside the World.","format!(\"check-{}\", std::process::id())","smell")
f("DUP","hooks-session","ecosystem by id",A+"activate.rs:45",[A+"servers.rs:329"],"Ecosystem lookup by linear scan of the map vs parse+get.","catalog.ecosystems().ecosystems.iter().find(|(e, _)| e.as_str() == id)","smell")
f("DUP","paths-files","whether a directory holds an entry",A+"activate.rs:51",[A+"environments.rs:371"],"activate checks holds with is_file; holds_entry also takes directories and patterns.","if !env.join(&a.holds).is_file() {","drift")
f("DUP","paths-files","a file's bytes or none when absent",A+"project.rs:252",["crates/forge-capabilities/src/store.rs:128","crates/forge-app/src/hook/store.rs:145"],"NotFound -> None read written three times.","Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),","smell")
with open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/p1/p00.findings.jsonl','w') as o:
    for x in X: o.write(json.dumps(x)+"\n")
print(len(X))
