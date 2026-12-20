import json
F=[]
def f(code,family,concept,at,others,what,evidence,severity,inp=""):
    F.append({"code":code,"family":family,"concept":concept,"at":at,"others":others,"what":what,"evidence":evidence,"severity":severity,"input":inp,"verdict":"confirmed","gap":"G5"})
f("DUP","git-change-turn","changed files there now","crates/forge-check/src/exec/files.rs:110",["crates/forge-check/src/change.rs:369","crates/forge-check/src/change.rs:164","crates/forge-sdk/src/action.rs:165"],
 "Tree::existing re-reads the disk with is_file, while the change already carries Change.existing (filled by a successful read and kept up to date by take_in). The two disagree on a changed file that exists but cannot be read.",
 "files.rs:110 `self.changed.iter().filter(|p| self.exists(p)).cloned().collect()` vs change.rs:369 `if let Some(now) = self.current(&p) { change.existing.insert(p.clone());`","drift",
 "a changed file made unreadable (chmod 000 src/a.py) after the edit: Change.existing omits it (Coverage::files and Change::deleted treat it as deleted), Tree::existing lists it as there")
f("DUP","tool-resolution-provision","install-complete marker of a package install","crates/forge-app/src/pack/install.rs:27",["crates/forge-tools/src/provision.rs:39","crates/forge-app/src/pack/install.rs:130"],
 "forge-app redeclares provision::MARKER's literal for test-project installs, and the marker's existence alone means installed (DR9): the key written into it is never read back.",
 "install.rs:27 `const INSTALLED_MARKER: &str = \".forge-installed\";` :130 `if !marker.is_file()`; provision.rs:39 `pub const MARKER: &str = \".forge-installed\";`","drift")
f("INV7","hooks-session","paths a snapshot leaves out","crates/forge-app/src/hook/snapshot.rs:20",["crates/forge-app/src/hook/snapshot.rs:215"],
 "Claude Code's worktree directory '.claude/worktrees' is a literal outside forge-app's host module, written twice in the same file (status filter and git add pathspec).",
 "snapshot.rs:20 `path.starts_with(\".claude/worktrees/\")`; :215 `\":(exclude).claude/worktrees\"`","smell")
f("DUP","state-cache","freshness stamp of a file","crates/forge-ecosystems/src/python/reach.rs:13",["crates/forge-model/src/memory.rs:20","crates/forge-model/src/ports.rs:56"],
 "reach keeps its own (len, mtime) stamp beside forge-model's Identity, without Identity's racy window. A reinstall does change site-packages' directory stamp (entries are removed and added), so no wrong answer was shown.",
 "reach.rs:16 `std::fs::metadata(path).ok().map(|m| (m.len(), m.modified().ok()))` vs memory.rs:35 `const RACY_NS: u64 = 2_000_000_000;`","drift")
f("DUP","paths-files","repository path of a unit-relative path","crates/forge-model/src/files.rs:220",["crates/forge-core/src/relpath.rs:84"],
 "forge-model's join keeps '.' segments while forge-core's drops them. Reads still succeed (the reader joins onto the root), but the path recorded in the trace and shown as evidence differs.",
 "files.rs:226 `format!(\"{base}/{rel}\")` vs relpath.rs:85 `.filter(|s| !s.is_empty() && *s != \".\")`","drift",
 "join(\"\", \"./pyproject.toml\"): forge-model gives './pyproject.toml' (trace key and Seen path), forge-core gives 'pyproject.toml'")
f("INV2","documents-config","binding of an item (nearest deciding entry)","crates/forge-app/src/project.rs:240",["crates/forge-model/src/decisions.rs:134","crates/forge-app/src/pipeline.rs:178","crates/forge-app/src/report/sources/machine.rs:129"],
 "setup_off recomputes whether an include setup is off from the setup's own forge.yaml entry, while Decisions::binding (07.10) also walks the enclosing packs. An include setup decided off by its pack is still proposed, and status does not list it as declined (07.19).",
 "project.rs:241-242 `let id = Decidable::Setup(setup.clone()); matches!(self.config.decisions.get(&id), Some(Decision::Off(_)))`","defect",
 "forge.yaml `decisions: {python: {off: legacy}, python/django: project}` in a Django project: binding of setup python/tools/ruff -> Off by python; setup_off -> false, so apply proposes ruff's include (needed by packs/python/django/rules/ruff.yaml) and status omits the 'declined' note")
f("DUP","tool-resolution-provision","key path under the table a config is found in","crates/forge-apply/src/desired/tools.rs:108",["crates/forge-tools/src/config/mod.rs:402"],
 "under() re-runs location() from the config file's directory to recover the Within that targets() already had and dropped. It agrees today because no tool location's file has a '/'.",
 "tools.rs:110-111 `match config::location(spec, root, dir) { Some(found) if found.file == file => match found.within {`","drift")
f("DUP","tool-run","named groups of a regex match","crates/forge-tools/src/config/mod.rs:378",["crates/forge-tools/src/read/lines.rs:12"],
 "code_place collects a regex's named groups inline; read/lines.rs fields_of does the same.",
 "config/mod.rs:381-385 `.capture_names().flatten().filter_map(|n| c.name(n).map(|m| (n.to_owned(), m.as_str().to_owned())))`","smell")
f("DUP","tool-run","field of a hit for a template (empty when absent)","crates/forge-tools/src/audit.rs:17",["crates/forge-tools/src/read/lines.rs:23","crates/forge-tools/src/read/mod.rs:202"],
 "The lookup 'a hit's field, empty when absent' for template rendering is written three times; read/mod.rs adds tool/file/dir, so the same `{tool}` placeholder renders differently in an audit skip than in a reader's message.",
 "audit.rs:17 `|n| Some(hit.fields.get(n).cloned().unwrap_or_default())`; lines.rs:24 same; read/mod.rs:199-203 `\"tool\" => Some(tool.clone()), ... n => fields.get(n).cloned().or(Some(String::new()))`","drift",
 "an audit skip `on` template naming {tool}: audit.rs renders '' (no field), a reader message renders the tool id")
f("DUP","servers","server failure of an unreadable file","crates/forge-ecosystems/src/typescript/types.rs:171",["crates/forge-ecosystems/src/type_server.rs:95","crates/forge-ecosystems/src/type_server.rs:208"],
 "TypeScript::check reads the file and builds the 'cannot read' failure inline, then (no wanted items) s.sync reads it again. The text declared() answers over may not be the text the server was shown.",
 "types.rs:171 `let text = read_text(file).ok_or_else(|| ServerError::Failed(format!(\"cannot read {}\", file.display())))?;` :173 `s.sync(file)?;`","drift")
f("ERR","servers","type service told of a session's units","crates/forge-app/src/hook/runtime/types.rs:70",["crates/forge-app/src/hook/runtime/types.rs:76","crates/forge-app/src/hook/runtime/types.rs:82"],
 "The answers to load, changed and unregister are dropped with `let _`, so a Failed or UnknownLanguage answer to a unit's load leaves no note at SessionStart.",
 "types.rs:70 `let _ = service.client.load(None);` :76 `let _ = service.client.changed(paths);` :82 `let _ = service.client.unregister(session);`","smell")
f("DUP","servers","whether a server has a file's current text","crates/forge-sdk/src/lsp.rs:131",["crates/forge-ecosystems/src/type_server.rs:94"],
 "Lsp::sync and TypeService::sync both read the file and show it only when the server lacks that text: Lsp keeps a hash per URI, TypeService keeps the whole text. A TypeService over an Lsp tracks it twice. Their failures for an unreadable file differ.",
 "lsp.rs:132 `ServerError::Failed(format!(\"{}: {e}\", file.display()))` vs type_server.rs:95 `failed(format!(\"cannot read {}\", file.display()))`","drift",
 "sync of a missing /p/a.ts: Lsp::sync -> '/p/a.ts: No such file or directory (os error 2)'; TypeService::sync -> 'cannot read /p/a.ts'")
f("DEAD","report-status","name of a run status in the check report","crates/forge-check/src/policy.rs:160",["crates/forge-app/src/check.rs:433"],
 "RunStatus derives Serialize with kebab-case names that nothing serialises (RunResult is not Serialize; json_report has its own match), so the derive and its 'advice-only' name are dead.",
 "policy.rs:160-161 `#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)] #[serde(rename_all = \"kebab-case\")]`","smell")
f("DUP","report-status","exit code of a run status","crates/forge-app/src/check.rs:118",["crates/forge-check/src/policy.rs:175"],
 "forge check maps RunStatus to Exit with its own match beside RunStatus::exit_code (which the JSON's `exit` uses). The two agree today.",
 "check.rs:118-122 `RunStatus::Pass | RunStatus::AdviceOnly => Exit::Done, RunStatus::Fail => Exit::No, RunStatus::NotRun => Exit::CouldNotRun` vs policy.rs:175-180","drift")
f("DUP","notes-text-output","forge-failure note of a failure","crates/forge-check/src/exec/shell.rs:96",["crates/forge-check/src/exec/action.rs:173","crates/forge-check/src/run/steps.rs:136","crates/forge-check/src/exec/action/code.rs:63"],
 "Rule-run failure notes are built by hand beside action::failure(job, text). Their texts differ in form: the hand-built ones start with '<rule>: ', failure()'s caller does not.",
 "shell.rs:96-99 `Note::new(NoteKind::ForgeFailure, format!(\"{}: the shell command exited {status} ({why})\", job.rule.id)).about(..)`; steps.rs:136 `format!(\"{}: the check broke\", job.rule.id)`; code.rs:63 `failure(job, format!(\"the extension {} broke\", ..))`","drift",
 "a broken extension gives 'the extension x broke' about rule r; a broken shell action gives 'r: the shell command exited 1 (...)' about rule r")
f("DUP","hooks-session","forge-failure note of a failure","crates/forge-app/src/hook/mod.rs:124",["crates/forge-app/src/hook/decide/mod.rs:465","crates/forge-app/src/hook/mod.rs:102","crates/forge-app/src/hook/mod.rs:130","crates/forge-app/src/hook/runtime/effects.rs:19","crates/forge-app/src/hook/runtime/mod.rs:376","crates/forge-app/src/hook/runtime/mod.rs:431","crates/forge-app/src/hook/turn.rs:294","crates/forge-app/src/hook/turn.rs:401"],
 "Eight hook sites build ForgeFailure notes by hand. decide::failed takes only &HookError and returns an Effect, so no single constructor serves them.",
 "hook/mod.rs:124 `Note::new(NoteKind::ForgeFailure, format!(\"The session store could not be locked: {e}\"))`; decide/mod.rs:465 `pub(crate) fn failed(e: &HookError, what: &str) -> Effect`","smell")
f("RACE","hooks-session","line appended to a log file","crates/forge-app/src/hook/runtime/effects.rs:32",["crates/forge-core/src/world/debug.rs:20","crates/forge-capabilities/src/log.rs:93","crates/forge-services/src/server.rs:129"],
 "The hook runtime's append() writes each line with writeln!, which issues two write calls (the text, then the newline). Two hooks appending to the same log (the verdicts log, the env file) at once can interleave mid-line. debug.rs writes each line in one call for exactly this reason, and the capabilities log writes all lines in one call.",
 "effects.rs:32 `writeln!(f, \"{l}\")` vs debug.rs:19-20 `// One write per line: lines of concurrent hooks do not interleave. let _ = file.write_all(format!(\"{line}\\n\").as_bytes());`","drift",
 "two PostToolUse hooks of parallel tool calls appending to verdicts_log at the same moment: 'A' 'B\\n' '\\n' gives the line 'AB' and an empty line")
f("DUP","paths-files","line appended to a log file","crates/forge-app/src/hook/runtime/effects.rs:25",["crates/forge-core/src/world/debug.rs:16","crates/forge-capabilities/src/log.rs:91","crates/forge-services/src/server.rs:129"],
 "Four implementations of 'make the directory, open create+append, write lines', each with its own error handling (ignored, returned, .ok()) and file mode (FILE_MODE only in the capabilities log).",
 "debug.rs:16 / effects.rs:30 / log.rs:91 / server.rs:133 `std::fs::OpenOptions::new().create(true).append(true)`","smell")
f("DUP","notes-text-output","regex escaping of a text","crates/forge-check/src/exec/pattern.rs:52",["crates/forge-check/src/exec/keys/doc.rs:51","crates/forge-core/src/glob.rs:346"],
 "A hand escaper sits beside fancy_regex::escape. It also escapes & - ~, which matters only inside a character class.",
 "pattern.rs:55 `if \"\\\\.+*?()|[]{}^$#&-~\".contains(c)` vs fancy-regex 0.19.2 is_special `'\\\\' | '.' | ... | '$' | '#'`","smell",
 "pattern `[{key}]` with key 'a-z': regex_escape gives `[a\\-z]` (three literals), fancy_regex::escape gives `[a-z]` (a range)")
f("DUP","extensions","quoted strings of a text","crates/forge-extensions/src/python/alembic/fk_index.rs:115",["crates/forge-extensions/src/python/alembic/mod.rs:15"],
 "Two quoted-string regexes in one pack: one keeps empty strings, the other drops them.",
 "fk_index.rs:116 `regex!(r#\"[\"']([^\"']*)[\"']\"#)` vs mod.rs:16 `regex!(r#\"[\"']([^\"']+)[\"']\"#)`","drift",
 "text `''`: strings() -> [\"\"], quoted_ids() -> []")
f("DR7","servers","text of a server not ready in time","crates/forge-services/src/start.rs:189",["crates/forge-services/src/error.rs:46"],
 "The start wait's failure becomes prose (Event::StartFailed(String)) at the spot where it happens, restating ServiceError::NotReady's text without the label, instead of staying typed.",
 "start.rs:189-193 `Event::StartFailed(format!(\"not ready within {} s; see {}\", ..))` vs error.rs:46 `#[error(\"{label} was not ready within {secs} s; see {log}\")]`","smell")
f("DUP","notes-text-output","whitespace collapsed","crates/forge-app/src/hook/review.rs:61",["crates/forge-check/src/exec/files/sets.rs:146"],
 "The same whitespace collapse is written in two crates.",
 "review.rs:61 `input.to_string().split_whitespace().collect::<Vec<_>>().join(\" \")`; sets.rs:146 `m.as_str().split_whitespace().collect::<Vec<_>>().join(\" \")`","smell")
f("DUP","ecosystems","regex compiled once","crates/forge-ecosystems/src/python/mod.rs:49",["crates/forge-extensions/src/support/mod.rs:24","crates/forge-ecosystems/src/python/environment.rs:88","crates/forge-ecosystems/src/python/requirements.rs:13","crates/forge-ecosystems/src/python/requirements.rs:92","crates/forge-ecosystems/src/typescript/mod.rs:73"],
 "forge-extensions has a regex! macro; forge-ecosystems writes the same LazyLock<Regex> + expect by hand at each site.",
 "python/mod.rs:49 `static RUN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r\"[-_.]+\").expect(\"a valid regex\"));` vs support/mod.rs:26-27","smell")
f("DUP","ecosystems","PEP 503 normalised name of a distribution","crates/forge-ecosystems/src/python/reach.rs:273",["crates/forge-ecosystems/src/python/mod.rs:48"],
 "reach normalises distribution names by hand beside the ecosystem's pep503. They differ on leading and trailing separators.",
 "reach.rs:280 `if dash && !out.is_empty() { out.push('-'); }` (drops leading and trailing runs) vs mod.rs:50 `RUN.replace_all(&name.to_lowercase(), \"-\")`","drift",
 "'_foo': pep503 -> '-foo', reach normalized -> 'foo'; 'foo-' -> 'foo-' vs 'foo' (names a valid PEP 508 distribution never has)")
f("DUP","other","running version of Forge in the launcher","crates/forge-launcher/src/lib.rs:231",["crates/forge-launcher/src/lib.rs:95"],
 "perform's not_downloaded names FORGE_VERSION directly while decide reads Situation.running (set to FORGE_VERSION). They are equal in production, and nothing keeps them so.",
 "lib.rs:231 `LauncherNote::NotDownloaded { pinned, running: FORGE_VERSION, download }` vs lib.rs:95 `running: FORGE_VERSION,`","drift")
f("DUP","extensions","agent hint text of a removed public API","crates/forge-extensions/src/python/public_api.rs:23",["crates/forge-extensions/src/typescript/public_api.rs:18"],
 "The same agent-facing sentence is declared twice.",
 "both: `const MAJOR: &str = \"if the removal is intended for a major version, ask the user to accept this change\";`","drift")
f("DUP","apply-writing","key path joined for display","crates/forge-apply/src/change.rs:96",["crates/forge-apply/src/place.rs:132"],
 "Edit::fmt joins KeyPath segments itself instead of using KeyPath's Display.",
 "change.rs:96 `write!(f, \"add {}\", key.segments().join(\".\"))` vs place.rs:134 `f.write_str(&self.0.join(\".\"))`","drift")
f("DUP","test-harness","notes of a kind (test support)","crates/forge-tests/tests/forge/s05_norms_capabilities_setups/capabilities.rs:76",["crates/forge-tests/src/report.rs:10","crates/forge-tests/src/state.rs:190","crates/forge-tests/src/run.rs:353","crates/forge-tests/src/project.rs:480","crates/forge-tests/tests/forge/s07_decisions/file_and_decisions.rs:53","crates/forge-tests/tests/forge/s07_decisions/file_and_decisions.rs:225"],
 "Note filtering is written in five harness helpers. selector_notes filters by text, not kind, and two s07 tests read Forge's notes directory on disk instead of going through the binary (forge-tests' boundary).",
 "capabilities.rs:77 `.filter(|n| n[\"text\"].as_str().is_some_and(|t| t.contains(\"selector\")))`; file_and_decisions.rs:53 `some_file_has(&p.repo_state().join(\"notes\"), \"forge.yaml\")`","smell")
f("DUP","test-harness","status entry by id (test support)","crates/forge-tests/src/report.rs:72",["crates/forge-tests/src/report.rs:63","crates/forge-tests/tests/forge/s05_norms_capabilities_setups/capabilities.rs:70"],
 "A status entry is looked up in one section (entry) or anywhere in the JSON (find_id, which capability_status uses). The deep form can return an object of another section that has the same id.",
 "report.rs:72-79 `map.values().find_map(|v| find_id(v, id))` vs report.rs:63-68 one-level lookup","smell")
f("PERF","tests","whether a rule calls a served operation","crates/forge-app/src/pack/judge.rs:227",["crates/forge-model/src/plan.rs:242"],
 "The pack-test judge asks whether any of the rule's enforcements calls a served operation, while the plan asks only the in-effect ones. A case whose served enforcement is not in effect is run a second time without servers, with nothing to compare.",
 "judge.rs:229 `rule.enforce.iter().any(|e| e.served_tools(catalog).next().is_some())` vs plan.rs:244 `self.enforcements.iter().filter(|e| e.in_effect())`","smell")
f("DR5","packs-loading-model","include setup of a tool","crates/forge-packs/src/model/support.rs:528",["crates/forge-core/src/ids.rs:260"],
 "An infallible id composition (<pack>/tools/<tool>, always valid by the id grammars) is written as format + parse + .ok(), so the type suggests a failure that cannot happen. PackId::child shows the typed form.",
 "support.rs:528 `crate::ids::SetupId::parse(&format!(\"{pack}/tools/{}\", self.id)).ok()`","smell")
f("DOC","tests","spec items left untested in chapter 06","crates/forge-tests/tests/forge/s06_tools.rs:21",["crates/forge-tests/tests/forge/s06_tools/servers.rs:37","crates/forge-tests/tests/forge/s06_tools/servers.rs:217","crates/forge-tests/tests/forge/s06_tools/servers.rs:579","crates/forge-tests/tests/forge/s06_tools/servers.rs:606"],
 "The chapter's module doc lists 06.123, 06.126, 06.133 and 06.137 as having no test, yet servers.rs tests each of them.",
 "s06_tools.rs:21-23 '06.123, 06.125, 06.126, ... 06.133, ... 06.137' vs `fn s06_123_b_...`, `fn s06_126_b_...`, `fn s06_133_a_...`, `fn s06_137_...`","drift")
f("DUP","tests","forge block marker lines","crates/forge-tests/tests/forge/s10_apply.rs:47",["crates/forge-apply/src/edit/block.rs:35","crates/forge-tests/tests/forge/s10_apply/tools.rs:191"],
 "The test oracle drops every line containing '# forge:', while the product's markers are exactly the BEGIN and END lines. tools.rs parses them a third way. A user line holding '# forge:' is invisible to comparisons made through unmarked.",
 "s10_apply.rs:48 `text.lines().filter(|l| !l.contains(\"# forge:\"))` vs block.rs:35 `l.trim() == BEGIN`","smell",
 "a hook-manager file with a user comment '# forge: keep' outside the block: if apply lost that line, a test comparing unmarked() texts would still pass")
f("GAP","tests","uncovered version note","crates/forge-tests/tests/forge/s06_tools/resolution.rs:292",["crates/forge-tests/tests/forge/s06_tools/versions.rs:59","spec/06-tools.md:244"],
 "s06_28 asserts the same note text s06_36 asserts without `uncovered: absent`, so 06.28's effect (resolving to not-covered rather than resolving and refusing each call) is not shown: the test passes with the option ignored.",
 "resolution.rs:303 and versions.rs:68 both `\"not enforced: no Forge tool file covers gg {v} (Forge drives gg 99.0.0 and later)\"`","drift")
f("VIS","test-harness","harness items used only inside the harness","crates/forge-tests/src/process.rs:148",["crates/forge-tests/src/process.rs:153","crates/forge-tests/src/process.rs:158","crates/forge-tests/src/process.rs:174","crates/forge-tests/src/process.rs:209","crates/forge-tests/src/process.rs:241","crates/forge-tests/src/terminal.rs:74","crates/forge-tests/src/session.rs:297","crates/forge-tests/src/state.rs:55","crates/forge-tests/src/state.rs:119","crates/forge-tests/src/selector.rs:46","crates/forge-tests/src/selector.rs:166","crates/forge-tests/src/paths.rs:59","crates/forge-tests/src/paths.rs:234","crates/forge-tests/src/selector.rs:26","crates/forge-tests/src/serve.rs:17","crates/forge-tests/src/terminal.rs:18","crates/forge-tests/src/process.rs:15"],
 "All 17 listed pub items (grepped one by one) have no use under crates/forge-tests/tests and could be pub(crate).",
 "grep over crates/forge-tests/tests: 0 uses each of `.pid()`, `.stdout()`, `.stderr()`, `.kill()`, `wait_for`, `terminate`, `hooks_at_once`, `capability_log_path`, `load_errors`, `shipped_config_path`, `BUILD_PROFILE`, `PASSED_THROUGH`, `DUMMY_KEY`, `START_SECS`, `EXPECT_SECS`, `FINISH_SECS`","smell")
f("DUP","pack-data","format-files op of terraform vs tofu","packs/terraform/tools/tofu.yaml:25",["packs/terraform/tools/terraform.yaml:46","packs/terraform/rules/fmt.yaml:7","crates/forge-tools/src/ops.rs:295"],
 "tofu, terraform's substitute, declares format-files as a bare [fmt] taking no files. Nothing checks a substitute against the operation it stands in for (OpFiles is checked only at load, against the rule's tool), so terraform/fmt's files action runs `tofu fmt` without the changed files.",
 "tofu.yaml:25 `\"format-files\": [fmt]` :29 `{rest: true}` vs terraform.yaml:46 `[fmt, '{files}']` :50 `{rest: true, files: many}`; ops.rs:295 only `{files}` passes files","defect",
 "an OpenTofu repository (a *.tofu file) whose change edits modules/net/main.tf: terraform/fmt runs `tofu fmt` in the run directory, formatting that directory's other files and leaving modules/net/main.tf unformatted")
f("INV4","conditions-plan","operations lock-sync asks of a manager's tool","crates/forge-check/src/functions/locks.rs:22",["crates/forge-check/src/functions/locks.rs:23","crates/forge-check/src/functions/locks.rs:26"],
 "The operation names lock-sync calls are engine literals that pack tool files must match, checked nowhere at load. lock-sync's `with` is parsed at run time from untyped JSON (DR1).",
 "locks.rs:22-23 `const CHECK_OP: &str = \"lock-check\"; const WRITE_OP: &str = \"lock\";` :26-29 `struct SyncWith { tool: String }`; no 'lock-check' in crates/forge-packs/src","drift",
 "a manager tool file naming its operation `lock-verify` loads without an issue; lock-sync then fails when it runs ('no op lock-check')")
f("GAP","docs-ci","generated docs mascot","docs/src/components/forge-mascot.js:1",["docs/mascot/build.py",".github/workflows/ci.yml:125"],
 "forge-mascot.js is generated from docs/mascot/mascot.frames by build.py, and no CI step regenerates or compares it.",
 "forge-mascot.js:1 '// <forge-mascot>: generated by build.py from mascot.frames; edit that file instead.'; docs/package.json:8 build has no mascot step","drift")
f("DOC","docs-ci","test binaries CI runs","/.github/workflows/ci.yml:88".lstrip('/'),["crates/forge-tests/src/bin/forge-t.rs:36","crates/forge-packs/tests/schemas.rs:25","crates/forge-cli/tests/refusals.rs:1"],
 "The CI comment says nextest runs 'both test binaries (forge, packs)', but `nextest run --workspace` runs seven (forge, packs, refusals, core, guard, conditions, schemas), and the macOS filter binary(forge) leaves six out without saying so.",
 "ci.yml:88 '`cargo t`: builds forge-cli, then nextest runs both test binaries (`forge` behaviours, `packs` cases)'; ci.yml:94 `cargo t --profile ci -E 'binary(forge)'`","smell")
f("GAP","docs-ci","pinned tooling for gates",".github/workflows/ci.yml:41",[".github/workflows/ci.yml:43",".github/workflows/ci.yml:87",".github/workflows/ci.yml:121"],
 "CI's gates use tooling with no pinned version: pyyaml is installed unpinned, the qlty CLI's version is named nowhere (only the install action is SHA-pinned), and bun is 1.4.4 in the test job but 1.4.2 in the docs job.",
 "ci.yml:41 `pip install --quiet pyyaml`; :43 `uses: qltysh/qlty-action/install@fce2563...` (no version input); :87 `bun-version: 1.4.4`; :121 `bun-version: 1.4.2`","drift")
f("DOC","docs-ci","run policy table","docs/src/content/docs/lifecycle/commit-ci.mdx:53",["spec/08-runs.md:79","spec/08-runs.md:161","docs/src/content/docs/lifecycle/index.mdx:25"],
 "The docs copy run-policy cells from 08.6, and commit-ci's copy contradicts the spec: the full report lists ratchet matches as advice, while 08.6/08.28 say base-relative enforcements are not applicable, what the project has is not a finding, and a note says so.",
 "commit-ci.mdx:53 '| ratchets (`no-increase`) | compared with the base | matches listed as advice |' vs 08-runs.md:161-163 '**08.28** In the full report, a base-relative enforcement ... is `not-applicable`: what the project already has is not a finding'","defect",
 "a reader of commit-ci.mdx running `claude-forge check --all` on a repo with a no-increase rule expects its matches as advice; Forge lists the rule as not applicable with a note")
f("DUP","spec","project tool and command model override","spec/06-tools.md:183",["spec/02-packs.md:70","spec/02-packs.md:71","spec/06-tools.md:171"],
 "Overrides are specified twice: 02.29 (project layer `.forge/commands`) and 06.8 (a project pack's `commands/`) each describe one of the two paths compile_commands implements, and 02.30 and 06.3 restate the tool override. No item states both command paths.",
 "02.29 '`.forge/roles/<name>.yaml` and `.forge/commands/<id>.yaml` add ... or override'; 06.8 'A project pack's `commands/<cmd>.yaml` that has a bundled command's name replaces that command model whole'; support.rs:71 '(06.8, 02.29)'","smell")
with open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/c05-unsure-b.findings.jsonl','w') as fh:
    for x in F: fh.write(json.dumps(x,ensure_ascii=False)+"\n")
R=[
 {"id":"crates/forge-tools/src/read/lines.rs:23 plain","concept":"field of a hit for a template (empty when absent)","family":"tool-run","kind":"owner","same_as":[],"note":"Split from 'named groups of a regex match' (G5 g04 M40)."},
 {"id":"crates/forge-tools/src/audit.rs:17 skip_for (closure)","concept":"field of a hit for a template (empty when absent)","family":"tool-run","kind":"copy","same_as":["crates/forge-tools/src/read/lines.rs:23"],"note":"identical closure"},
 {"id":"crates/forge-tools/src/read/mod.rs:198 ReadContext render","concept":"field of a hit for a template (empty when absent)","family":"tool-run","kind":"copy","same_as":["crates/forge-tools/src/read/lines.rs:23"],"note":"adds tool/file/dir: differs for {tool}"},
 {"id":"crates/forge-ecosystems/src/python/reach.rs:273 normalized","concept":"PEP 503 normalised name of a distribution","family":"ecosystems","kind":"copy","same_as":["crates/forge-ecosystems/src/python/mod.rs:48"],"note":"drops leading/trailing separator runs; pep503 keeps them"},
 {"id":"crates/forge-ecosystems/src/python/mod.rs:48 pep503","concept":"PEP 503 normalised name of a distribution","family":"ecosystems","kind":"owner","same_as":[],"note":"regex [-_.]+ -> '-'"},
 {"id":"crates/forge-sdk/src/lsp.rs:131 Lsp::sync","concept":"whether a server has a file's current text","family":"servers","kind":"copy","same_as":["crates/forge-ecosystems/src/type_server.rs:94"],"note":"hash per URI vs TypeService's whole text; failure text differs"},
 {"id":"crates/forge-ecosystems/src/type_server.rs:94 TypeService::sync","concept":"whether a server has a file's current text","family":"servers","kind":"owner","same_as":[],"note":""},
 {"id":"crates/forge-app/src/hook/runtime/effects.rs:25 append","concept":"line appended to a log file","family":"hooks-session","kind":"copy","same_as":["crates/forge-core/src/world/debug.rs:9"],"note":"writeln! per line: two write calls, can interleave"},
 {"id":"crates/forge-check/src/run/steps.rs:136 (catch_unwind note)","concept":"forge-failure note of a failure","family":"conditions-plan","kind":"copy","same_as":["crates/forge-check/src/exec/action.rs:173"],"note":"text prefixed with rule id"},
]
with open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/c05-unsure-b.rows.jsonl','w') as fh:
    for x in R: fh.write(json.dumps(x,ensure_ascii=False)+"\n")
print(len(F),len(R))
