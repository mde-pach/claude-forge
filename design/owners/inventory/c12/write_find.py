import json
G="G12"
F=[]
def f(code,family,concept,at,others,what,evidence,severity,inp=""):
    d={"code":code,"family":family,"concept":concept,"at":at,"others":others,"what":what,"evidence":evidence,"severity":severity}
    if inp: d["input"]=inp
    d["verdict"]="confirmed"; d["gap"]=G
    F.append(d)

f("RACE","hooks-session","session store item update","crates/forge-app/src/hook/mod.rs:120",
 ["crates/forge-app/src/hook/event.rs:67","crates/forge-app/src/hook/decide/post.rs:177","crates/forge-app/src/hook/decide/post.rs:147","crates/forge-app/src/hook/decide/stop.rs:38","crates/forge-app/src/hook/store.rs:239","crates/forge-app/src/hook/store.rs:270","crates/forge-app/src/hook/store.rs:282","crates/forge-app/src/hook/runtime/effects.rs:43","crates/forge-app/src/hook/runtime/effects.rs:49","crates/forge-app/src/hook/runtime/effects.rs:51","spec/09-session.md:393"],
 "post-tool, post-tool-types, stop and session-start load the session state WITHOUT the store lock and decide on it; the lock is taken only to perform effects. Three of their effects replace a whole item computed from that stale read instead of re-reading under the lock: Effect::Told (post-tool capability trigger, replaces told.json), Effect::NotEnforced (post-tool, replaces not_enforced.json from ctx.state.not_enforced) and Effect::SetTurn (stop, replaces turn.json from ctx.state.turn). A concurrent hook's update of the same item between the unlocked read and the locked write is lost, which 09.107 forbids; the 09.107 test covers only Hold, an update that re-reads.",
 "fn locks_while_deciding(self) -> bool { !matches!(self, EventName::PostTool | EventName::PostToolTypes | EventName::Stop | EventName::SessionStart) } ... Effect::Told(memory) => store.set_told(&memory)?, Effect::NotEnforced(told) => store.set_not_enforced(&told)?",
 "defect","Two parallel tool calls in one batch (s.post_tools_at_once): post-tool A runs rule X which cannot run, post-tool B runs rule Y which cannot run. Both load not_enforced={} unlocked; A writes {X}, B writes {Y}. Only Y is remembered, so A's 'not checking X' is told again or 'Forge checks every rule again' is wrong later. Same for told.json: pre-tool C (locked) records capability K as given while post-tool A (state read before) writes its memory without K, so K is given again.")
f("RACE","report-status","notes file update","crates/forge-app/src/hook/notes.rs:81",
 ["crates/forge-app/src/hook/notes.rs:56","crates/forge-app/src/hook/mod.rs:105","crates/forge-app/src/status.rs:46","crates/forge-app/src/apply/mod.rs:234"],
 "The repository's notes file (<state>/<repo-id>/notes/hooks.json) is shared by every session's hooks and by forge status/apply, but NoteStore::record is an unlocked read-modify-write (called after the session lock is dropped) and NoteStore::take reads then removes. Concurrent recorders lose each other's notes; a note recorded between take's read and its remove_file is deleted unseen.",
 "let mut all = self.stored().unwrap_or_default(); ... write_json(&self.file, &all)  /  let notes = self.read(); let _ = std::fs::remove_file(&self.file);",
 "defect","Two post-tool hooks of one batch both fail to reach the type service and record different forge-failure notes at once: both read [] and the second write leaves one note. Or forge status runs take() while a Stop hook records a note: the note is removed without ever being shown.")
f("DUP","servers","start of the type service","crates/forge-app/src/hook/runtime/types.rs:91",
 ["crates/forge-services/src/start.rs:119","crates/forge-services/src/start.rs:163","crates/forge-services/src/lifecycle.rs:131"],
 "The SessionStart hook starts the type service itself (StartLock, ping, spawn_detached of `forge serve types`) instead of going through Starter::ensure and the Supervisor. It neither reads nor writes the supervision record, so a server the lifecycle put in gave-up or failed (retry wait) is started again; it also never checks the fingerprint. Two places transition the Service lifecycle (DR10).",
 "let lock = StartLock::take(&service.place.lock, until, &HOOK_WAITS).ok(); if lock.is_some() && service.client.ping().is_err() { ... world.proc.spawn_detached(&inv) ...",
 "defect","The type service stopped restart_limit+1 times within the window, so <state>/<repo-id>/types.supervision.json says gave-up and forge check refuses to start it; the next SessionStart (register fails, ping fails) spawns `forge serve types` anyway.")
f("RACE","servers","supervision record update","crates/forge-services/src/start.rs:127",
 ["crates/forge-services/src/start.rs:147","crates/forge-services/src/start.rs:76","crates/forge-services/src/types/service/host.rs:97","crates/forge-services/src/start.rs:165"],
 "Starter::ensure loads <server>.supervision.json, steps it and saves it back with no lock (the start lock covers only the spawn); the server itself overwrites it with a fresh Supervisor (restarts and notes dropped) when it ends, also unlocked. Last writer wins: restarts counted by one starter are lost to another, and a server ending after a starter saved Ready resets the newer server's record.",
 "let mut sup = load_record(place, label); ... let result = sup.drive(...); save_record(place, &sup)?;  /  save_ended(place, &super::super::client::label());",
 "defect","Stale service S1 is replaced: starter saves Ready{fp2} for S2; S1 exits afterwards and save_ended writes Absent with no restarts. When S2 then crashes, the next ensure sees Absent (not Ready), steps StartRequested instead of Exited, so the crash is not counted toward restart_limit and gave-up is never reached however often S2 crashes in that pattern. Conversely a starter that read Ready before an idle stop saves Ready after it, and the next starter counts the idle stop as a crash ('stopped (...) and was started again').")
f("RACE","hooks-session","hook plan cache freshness","crates/forge-app/src/hook/cache.rs:432",
 ["crates/forge-app/src/hook/cache.rs:340","crates/forge-app/src/hook/cache.rs:364","crates/forge-app/src/hook/runtime/planning.rs:197","crates/forge-app/src/hook/runtime/planning.rs:211"],
 "PlanCache::store computes the cache key by re-reading forge.yaml, the personal file, the records and .forge/ at store time, not from the bytes the plan was built from. An input that changes between planning and storing is fingerprinted at its new value, so a plan built from the old inputs is stored as fresh for the new ones.",
 "pub(crate) fn store(&self, inputs: &Inputs<'_>, mut plan: SessionPlan) -> ... { plan.key = fingerprint(inputs, &plan.files()); write_json(&self.file, &plan)?;",
 "defect","A post-tool hook loads forge.yaml (rule R on) and plans; meanwhile the person (or `forge apply`) turns R off in forge.yaml; the hook then stores the plan keyed on the new forge.yaml. Every later hook finds the cache fresh and keeps enforcing R until another input changes.")
f("RACE","test-harness","exclusive lock on a test project install","crates/forge-app/src/pack/install.rs:131",
 ["crates/forge-app/src/pack/mod.rs:129","crates/forge-core/src/world/home.rs:222","crates/forge-core/src/release.rs:41"],
 "test-projects/<hash>/ lives in the machine-wide cache root but its install is serialised only by an in-process Mutex; a second `forge pack test` process bypasses it, removes the directory and reinstalls while the first installs into it or runs cases from it.",
 "let lock = self.installs.lock().map(|mut m| m.entry(name.to_string()).or_default().clone()).ok(); let _held = lock.as_ref().map(|l| l.lock()); if !marker.is_file() { ... let _ = std::fs::remove_dir_all(&project);",
 "defect","Two `forge pack test` runs (two CI jobs on one machine, or two terminals) with a case of the same tests.deps: both see no marker, process B runs remove_dir_all(test-projects/<hash>) while A's uv install writes into it; A's case fails with a missing environment.")
f("RACE","tool-run","shell action tool launcher","crates/forge-check/src/exec/shell.rs:245",
 ["crates/forge-check/src/exec/shell.rs:234","crates/forge-check/src/run/steps.rs:131","crates/forge-app/src/exec.rs:105"],
 "tool_path writes bin/<unit>/<tool> in the run scratch with a truncating fs::write then chmod, and jobs of one step run in parallel (rayon par_iter). Two shell-action jobs of the same unit declaring the same tool rewrite the same launcher while the other may be executing it. The other launcher writer (exec.rs write_launchers) skips identical content and writes atomically: two answers to 'write a launcher script'.",
 "let text = format!(\"#!/bin/sh\\nexec {} \\\"$@\\\"\\n\", ...); std::fs::write(path, text)?; std::fs::set_permissions(path, ...0o755)?;",
 "defect","Two rules with shell actions `tools: [t]` in unit u run in the same parallel step: job B truncates runs/<id>/bin/u/t at the moment job A's sh opens it; A's sh reads an empty script, exits 0, and A's action reports success with no output (a false clean).")
f("RACE","git-change-turn","unstaged edits set aside","crates/forge-check/src/writes.rs:36",
 ["crates/forge-check/src/writes.rs:43","crates/forge-check/src/writes.rs:51","crates/forge-check/src/run.rs:173"],
 "Unstaged::set_aside checks `path.exists()` and then writes .git/<PATCH> with a plain fs::write (no create_new), so two commit-trigger runs in the same checkout both pass the check; the second overwrites the first's patch and the restores conflict.",
 "if path.exists() { return Err(left_behind()); } let patch = git.run(&[\"diff\", ...])?; ... std::fs::write(&path, &patch)",
 "defect","A pre-commit `forge check` and a manual `forge check --staged` start together with unstaged edits: both diff, both write the same patch path and `git checkout -- .`; A applies and deletes the patch; B's `git apply` then fails (file gone / already applied) and B ends not-run telling the person their edits are kept in a patch that no longer exists.")
f("RACE","tool-resolution-provision","PATH directory of a pinned tool","crates/forge-tools/src/provision/path.rs:25",
 ["crates/forge-tools/src/provision/path.rs:68","crates/forge-tools/src/provision/path.rs:44","crates/forge-core/src/world/home.rs:195","spec/06-tools.md:582"],
 "<cache>/path/ is machine-wide, but link_path_dirs links each pin of the CURRENT catalog and prunes every entry it does not know. Repositories run by different Forge versions (the launcher runs the version each record pins) or with different project packs overwrite each other's links and delete each other's tool directories, while their sessions' PATH points there.",
 "prune_path_root(&self.home.path_root(), &keep); ... _ => { let _ = fs::remove_dir_all(&p).or_else(|_| fs::remove_file(&p)); }",
 "defect","Repo A pins Forge 1.0 (tool T pinned 0.5, provision.path [t]); repo B pins Forge 1.1 (T pinned 0.6). `forge apply` in B relinks <cache>/path/T/t to 0.6: the agent in A's open session now runs t 0.6 while A's rules run 0.5. If 1.1 drops T's pin, B's apply removes <cache>/path/T and A's agent gets 'command not found'.")
f("RACE","servers","MCP server settings file","crates/forge-services/src/mcp/mod.rs:180",
 ["crates/forge-services/src/mcp/proxy.rs:212","crates/forge-app/src/servers.rs:222","crates/forge-core/src/world/home.rs:217"],
 "The MCP server's home is <cache>/servers/<tool>/home, one per machine, but write_settings rewrites its owned section with the languages that hold in THIS project (06.141). Sessions of two repositories rewrite it in turn (unlocked read-modify-write); a server started or restarted by its supervisor reads the other project's language section.",
 "fn write_settings(path: &Path, settings: &Settings) ... let before = std::fs::read_to_string(path).unwrap_or_default(); let text = settings_text(settings, &before); ... write_atomic(path, ...)  /  home: self.world.home.server_home(&tool.id)",
 "defect","Session 1 in a Python repo starts the MCP server (section: python). Session 2 in a TypeScript repo starts it (section rewritten: typescript). Session 1's server crashes and the proxy restarts it: it reads typescript only, so Python symbols are no longer served in repo 1.")
f("RACE","tool-resolution-provision","cross-run version cache","crates/forge-tools/src/versions.rs:137",
 ["crates/forge-tools/src/versions.rs:76","crates/forge-tools/src/resolve.rs:634"],
 "The version cache is read once per process and written back whole at the end with no lock or re-read: concurrent processes (parallel hooks, a CLI run) lose each other's new entries, last writer wins. Only time is lost (06.12 is a cache).",
 "let Ok(st) = self.stored.lock() else { return }; ... let _ = write_atomic(&self.file, &bytes);",
 "smell","Two post-tool hooks each ask a new tool's version; each saves its own copy; one entry is lost and asked again next time.")
f("PERF","tool-resolution-provision","cross-run version cache","crates/forge-tools/src/versions.rs:91",
 ["crates/forge-tools/src/versions.rs:137"],
 "Every get/answer bumps the counter and marks the cache loaded, and save writes whenever it was loaded, so every hook process that resolves a tool rewrites <state>/facts/tool-versions.json even when nothing new was learned.",
 "st.counter += 1; let now = st.counter; ... pub fn save(&self) { if self.loaded.get().is_none() { return; } ... write_atomic(&self.file, &bytes);",
 "smell")
f("RACE","tool-run","launch and activation caches","crates/forge-app/src/exec.rs:44",
 ["crates/forge-app/src/exec.rs:62","crates/forge-app/src/activate.rs:109","crates/forge-app/src/activate.rs:116"],
 "launch.json (forge exec) and activation.json (forge activate) are unlocked read-modify-write caches: concurrent `forge exec` calls (the agent running tools in parallel) overwrite each other's launches. Only time is lost.",
 "let mut kept: Launches = read_json(&file).unwrap_or_default(); ... kept.launches.insert(...); let _ = write_json(&file, &kept);",
 "smell","Two parallel Bash calls run `ruff` and `mypy` through Forge's launchers: each reads {} and writes its own launch; one is planned again next call.")
f("DRIFT","state-cache","path of a state or cache file","crates/forge-app/src/exec.rs:44",
 ["crates/forge-app/src/activate.rs:109","crates/forge-services/src/server.rs:90","crates/forge-services/src/server.rs:91","crates/forge-tools/src/provision.rs:408","crates/forge-tools/src/provision.rs:423","crates/forge-tools/src/versions.rs:71","crates/forge-core/src/world/git.rs:57","crates/forge-app/src/remove.rs:39","crates/forge-check/src/scratch.rs:16","crates/forge-check/src/run.rs:205","crates/forge-app/src/hook/runtime/types.rs:205","crates/forge-app/src/pack/files.rs:69","crates/forge-core/src/world/home.rs:229"],
 "ARCHITECTURE gives forge-core 'the cache and state paths' (Home), yet a dozen state files are named where they are used: launch.json, activation.json, <server>.starting and <server>.supervision.json, tools/failures.json and .failures.lock, facts/tool-versions.json, facts/git-exe, runs/<id>, rules/<rule>, the store's types/ copies; remove.rs rebuilds record.toml by hand beside Home::machine_record, and pack/files.rs keeps server files by the 'types' name prefix. Nothing keeps these in step with spec 12's layout.",
 "let file = world.home.repo_state_dir(&repo).join(\"launch.json\");  /  let record = d.path().join(\"record.toml\");  /  lock: state.join(format!(\"{stem}.starting\"))",
 "drift")
f("DR9","hooks-session","hook plan cache reader","crates/forge-app/src/exec.rs:67",
 ["crates/forge-app/src/hook/cache.rs:406","crates/forge-app/src/hook/cache.rs:419","crates/forge-app/src/activate.rs:110"],
 "The plan cache file has a second reader: plan_key rebuilds its path with the literal \"project.json\" and reads its \"key\" field as untyped JSON, beside PlanCache (the owner, which names the file from the level). DR9: one reader per on-disk format.",
 "let file = world.home.plan_cache_dir(Some(repo)).join(\"project.json\"); let plan: serde_json::Value = read_json(&file).unwrap_or_default(); plan.get(\"key\")...",
 "drift")
f("DUP","paths-files","atomic replacement of a file","crates/forge-model/src/ports.rs:108",
 ["crates/forge-core/src/fs.rs:34","crates/forge-services/src/socket.rs:31","crates/forge-tools/src/provision/path.rs:44"],
 "MemoryFile::keep re-implements write-aside-then-rename (temp name .memory.<pid>) instead of forge_core::fs::write_atomic; and atomic replacement of a symbolic link exists twice with different temp schemes (socket::link: <at>.link-<pid> + rename; path.rs: tempfile make_in + persist).",
 "let aside = dir.join(format!(\".memory.{}\", std::process::id())); ... std::fs::rename(&aside, &self.path)",
 "drift")
f("RACE","apply-writing","rewrite of a file other processes read","crates/forge-app/src/forge_yaml.rs:138",
 ["crates/forge-tools/src/served.rs:130","crates/forge-check/src/exec/action.rs:238","crates/forge-core/src/fs.rs:29"],
 "forge.yaml (read by every hook's planning) is rewritten with a truncating fs::write, not write_atomic; served format results and an action's put-back also rewrite project files non-atomically. A concurrent reader sees an empty or partial file.",
 "std::fs::write(path, text).map_err(|e| AppError::io(path, e))?;",
 "defect","`forge apply` records a declined setup in forge.yaml while a post-tool hook of an open session loads it: the hook reads a truncated forge.yaml, the project config is refused and the hook answers no opinion with a config note.")
f("RACE","apply-writing","record update","crates/forge-apply/src/write.rs:168",
 ["crates/forge-apply/src/write.rs:174","crates/forge-apply/src/write.rs:114"],
 "write() performs changes with an optimistic per-file check, then writes the record built from the record it LOADED plus its own done changes, without re-reading it. Two applies at once: the second stops at the first file the first changed, then writes a record without the first's newer entries, so files Forge wrote lose their ownership in the record.",
 "let (done, failure) = perform_all(cs.changes().iter(), bases); let record = cs.record_with(done.iter().copied()); write_record(cs, bases, &record)?;",
 "smell","`forge apply` in two terminals of one repository: A writes x and y and records both; B fails at y (changed), writes a record from its pre-A load plus x, dropping A's entry for y; y is then an unowned file that remove leaves behind.")
f("RACE","hooks-session","session store sweep","crates/forge-app/src/hook/runtime/effects.rs:118",
 ["crates/forge-app/src/hook/runtime/effects.rs:129","crates/forge-app/src/hook/store.rs:182"],
 "SessionStart removes other sessions' stores idle longer than session_sweep without taking their store lock; a session resumed at that moment writes into a store being deleted.",
 "if p != store.dir() && p.is_dir() && last_touched(&p).is_some_and(...) { let _ = std::fs::remove_dir_all(&p); }",
 "smell","Session S idle for 3 days is resumed (`claude --resume`) while another session starts in the repo: S's SessionStart takes S's lock and writes turn.json while the other hook's remove_dir_all deletes the directory; S continues with an empty store.")
f("DUP","tool-run","run's tool table shared across threads","crates/forge-check/src/tools.rs:53",
 ["crates/forge-app/src/pipeline.rs:242","crates/forge-app/src/audit.rs:70"],
 "Three structs each hold a Mutex<ToolTable> and lock it around bind(...) for parallel callers: ToolBench (check), AppSetupRunner (setups), the auditor. One concept, three holders.",
 "table: Mutex<ToolTable>, ... let mut table = self.table.lock().unwrap_or_else(std::sync::PoisonError::into_inner); bind(&mut table, self.resolver, ...)",
 "drift")
f("DR10","hooks-session","review lifecycle transition","crates/forge-app/src/hook/decide/agents.rs:53",
 ["crates/forge-app/src/hook/decide/agents.rs:68","crates/forge-app/src/hook/decide/agents.rs:123","crates/forge-app/src/hook/decide/ask.rs:89","crates/forge-app/src/hook/review.rs:121"],
 "ReviewState has no transition function: Waiting, Running and Closing are built inline at four decision sites.",
 "let closing = Review { state: ReviewState::Closing { agent: agent.clone() }, ..review.clone() };",
 "drift")
f("DR10","tool-run","run lifecycle","crates/forge-check/src/run.rs:165",
 ["crates/forge-check/src/scratch.rs:27","crates/forge-check/src/writes.rs:37","crates/forge-check/src/policy.rs:162"],
 "The Run lifecycle (scratch created, unstaged set aside, guard, judge, restore, scratch removed on drop) is a procedure with no state enum or transition function; RunStatus is only an outcome. A killed run leaves runs/<id>/ and nothing sweeps runs/.",
 "let scratch = Scratch::create(self.repo_state, &run_id)?; ... let unstaged = if staged { Some(Unstaged::set_aside(self.git)?) } else { None };",
 "drift")
f("DUP","tool-resolution-provision","install of a release or environment into the cache","crates/forge-tools/src/provision.rs:459",
 ["crates/forge-launcher/src/download.rs:76","crates/forge-app/src/pack/install.rs:131","crates/forge-tools/src/provision.rs:98"],
 "Three install lifecycles with three disciplines: tool pins (file lock, complete-or-absent via marker/stage), Forge releases (file lock or try_lock, executable check), test projects (in-process mutex, marker). No Install state enum with one transition function (DR10); InstallState is only observed.",
 "lock.lock().map_err(...)?; if let Some(exe) = self.complete(pin, &dir) { return Ok(exe); }  /  let _held = lock.as_ref().map(|l| l.lock()); if !marker.is_file() {",
 "drift")
f("DR10","git-change-turn","turn transition","crates/forge-app/src/hook/turn.rs:269",
 ["crates/forge-app/src/hook/turn.rs:363","crates/forge-app/src/hook/turn.rs:219","crates/forge-app/src/hook/turn.rs:227","crates/forge-app/src/hook/turn.rs:240"],
 "Turn changes through two transition functions (on_person_prompt, on_stop) plus three with_* mutators performed as separate effects, not one transition function.",
 "pub(crate) fn on_person_prompt( ... pub(crate) fn on_stop(",
 "smell")
f("RACE","tool-run","call directory of an operation","crates/forge-check/src/exec/action/tool.rs:97",
 ["crates/forge-check/src/exec/action/code.rs:141","crates/forge-check/src/run/steps.rs:131"],
 "A call's work directory name joins rule id, unit dir, tool and op with '-' after replacing '/' by '-', which is not injective; two jobs of one parallel step can get the same calls/<name> and write their files over each other.",
 "let name = format!(\"{owner}-{}-{}-{}\", job.unit.dir.replace('/', \"-\"), call.tool, call.op);",
 "smell","Rule ts/eslint in unit react-app and rule ts/eslint-react in unit app, both calling eslint lint: both get calls/ts-eslint-react-app-eslint-lint.")
f("DUP","notes-text-output","line appended to a log file","crates/forge-app/src/hook/runtime/effects.rs:25",
 ["crates/forge-capabilities/src/log.rs:91","crates/forge-services/src/server.rs:125","crates/forge-core/src/world/debug.rs:16"],
 "Four append helpers. They differ: effects::append writes one syscall per line and creates verdicts.log with the umask's mode (0644), while the capability log is created 0600 and written in one write_all.",
 "std::fs::OpenOptions::new().create(true).append(true).open(path) ... for l in lines { writeln!(f, \"{l}\") }  /  .append(true).mode(FILE_MODE)",
 "drift","A verdict line (the reviewed tool input and reason) lands in <state>/<repo-id>/verdicts.log readable by other users (0644), the capability log beside it is 0600.")
f("RACE","report-status","audit's files in the working tree","crates/forge-app/src/audit.rs:240",
 ["crates/forge-app/src/audit.rs:298","crates/forge-app/src/audit.rs:316","crates/forge-check/src/scratch.rs:1"],
 "The audit writes forge_audit_<pid>_<n> files and example configs into the project's unit directory (not the run scratch) while hooks of an open session may list the working tree; a config example whose file template has no {stem} would be shared by audits running in parallel (rayon), and nothing requires {stem}.",
 "let empty = cwd.join(name); std::fs::write(&empty, \"\").ok()?;  /  if !config_at.exists() { w.write(&config_at, &fill(config)); }",
 "smell","`forge status` audits while the agent works: a post-tool hook's git status lists forge_audit_123_0.py as an untracked change and judges it.")
with open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/c12-conc.findings.jsonl','w') as o:
    for d in F: o.write(json.dumps(d)+"\n")
print(len(F))
