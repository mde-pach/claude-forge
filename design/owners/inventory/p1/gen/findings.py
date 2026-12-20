import json
H = "crates/forge-app/src/hook/"
A = "crates/forge-app/src/"
L = []
def f(code, fam, concept, at, others, what, ev, sev, inp=""):
    L.append({"code": code, "family": fam, "concept": concept, "at": at, "others": others, "what": what, "evidence": ev, "severity": sev, "input": inp})

# ---- defects
f("DUP", "units-placement", "unit holding a path", H+"cache.rs:47", ["crates/forge-model/src/units.rs:119", "crates/forge-check/src/exec/mod.rs:292", "crates/forge-tools/src/launch.rs:172", "crates/forge-guard/src/decider/discard.rs:56", "crates/forge-tools/src/served.rs:153"],
  "Placed::covers decides whether a path is in a placement by a prefix test over the placement's unit dirs; the model decides the unit of a path as the deepest unit holding it. A nested unit outside the placement is covered, and a root-unit placement ('') covers every unit. Used by the guard's policy selection (planning.rs:234) and the test-edit gate (pre.rs:189, post.rs:81).",
  "Placed::Units(dirs) => dirs.iter().any(|d| d.is_empty() || path == d || path.starts_with(&format!(\"{d}/\")))", "defect",
  "units '' and 'pkg'; a policy active only in the root unit (Where::Units([ROOT]), dirs ['']): a call made from cwd pkg/ gets the root-only policy applied (covers(\"pkg\") is true); same for a test-edits rule active in 'a' and a file 'a/b/test_x.py' where 'a/b' is its own unit")
f("DUP", "apply-writing", "norms that hold per pack", H+"cache.rs:291", ["crates/forge-apply/src/desired/norms.rs:111"],
  "The session plan recomputes each pack's holding norms without the cross-pack dedupe forge-apply's by_file applies when it writes the norms files; the norm updates (decide/norms.rs:15) then compare two different answers.",
  "holding: plan.norms().iter().filter(|n| n.pack.id == pack.id && n.placement.at().is_some()).map(|n| n.norm.text.trim().to_owned())  vs  if text.is_empty() || !seen.insert(text.clone()) { continue; }", "defect",
  "two active packs A and B that both hold the norm 'Use X.': apply writes it only in forge-A*.md; every new session tells the agent 'This project now uses B:\\nUse X.' although nothing changed")
f("DUP", "notes-text-output", "shell quoting of a word", H+"decide/events.rs:62", ["crates/forge-core/src/shell.rs:4", A+"activate.rs:171"],
  "SessionStart writes export lines with hand quoting: the launcher dir unquoted, a personal layer path in bare single quotes without escaping; forge_core::shell::quote is the owner.",
  "format!(\"export PATH={}:$PATH\", d.display()) ... format!(\"export {var}='{}'\", path.display())", "defect",
  "FORGE_HOME or the repository under '/Users/a b/' (space) or a path holding a single quote: the CLAUDE_ENV_FILE line is broken shell and PATH is not set for the agent's commands")
f("DR9", "report-status", "notes read from the notes file", H+"notes.rs:69", [H+"statusline.rs:36", "crates/forge-core/src/output.rs:273"],
  "The notes file has its own StoredNote format whose about is a plain string folded into the text on read, so Note.subject is always None; statusline dedupes not-checked rules by subject and so counts texts.",
  "Some(about) => Note::new(kind, format!(\"{about}: {}\", s.text))  /  .map(|n| n.subject.as_ref().map_or_else(|| n.text.clone(), ToString::to_string))", "defect",
  "two not-enforced notes about the same rule with different texts (e.g. two runs, two reasons): the status line says 'forge ◐ 2 not checked here' for one rule")
f("NAME", "notes-text-output", "text cut to a line and character cap", H+"budgets.rs:22", [H+"turn.rs:264", H+"decide/events.rs:216"],
  "TextCap.chars is documented as characters but apply counts bytes (l.len()); keep_prompt and notification cap by chars. A single line longer than the cap empties the text.",
  "if out.len() >= self.lines || self.chars.is_some_and(|c| used + l.len() + 1 > c) {", "defect",
  "Stop findings in non-ASCII text (2-byte chars): cut at about 3000 characters instead of 6000; one finding line of 7000 bytes: the agent reads only '(1 more lines)'")
f("DUP", "paths-files", "absolute path of a path a call names", H+"decide/events.rs:169", [H+"decide/pre.rs:41", "crates/forge-guard/src/context.rs:74"],
  "Two answers in the same hook: pre::absolute expands ~ and $HOME (copy of forge-guard Context::absolute), events::absolute_path does not; keep_before/outside_edit/repo_path use the latter.",
  "normalize_lexically(&if p.is_absolute() { p } else { ctx.scope.cwd.join(p) })  vs  forge_core::relpath::resolve(written, Some(&ctx.scope.cwd), home)", "defect",
  "an Edit/Write call with file_path '~/notes.md': the internals check sees $HOME/notes.md, while repo_path and the mirror use '<cwd>/~/notes.md' (judged as an outside file that does not exist)")
f("ERR", "git-change-turn", "file text at the turn's base", H+"runtime/mod.rs:124", [H+"runtime/edits.rs:76"],
  "An unreadable base copy becomes None, which callers read as 'the base did not have the file'; setup_edits then treats an existing file as created and writes the setup action's edit.",
  "BaseState::Copied => { std::fs::read(b.copy_of(&self.planning.scope.store.bases_dir(), path)).ok() }", "defect",
  "a file uncommitted at turn start whose copy under bases/<id>/files was removed (another process, disk full at copy time): after-edit runs it as created, write_action edits it")
f("ERR", "servers", "type service told of the session", H+"runtime/types.rs:67", [],
  "TypesEffect::Start returns on the first unit whose registration fails, so later units are never loaded; load/changed/unregister results are dropped.",
  "if !started { return; }  ...  let _ = service.client.load(None);", "defect",
  "type_units ['a','b'] and the service not answering within types_start: neither unit is loaded; with 'a' failing only transiently 'b' is skipped for the whole session")
# ---- drifts
f("DUP", "hooks-session", "Claude Code event of a hook word", H+"event.rs:30", [A+"host/hooks.rs:72"],
  "EventName carries a second event table beside the hook entries table, and they disagree for post-tool-types.",
  "#[strum(props(claude = \"PostToolUse\"))] PostToolTypes  vs  row(\"PostToolBatch\", Matcher::None, \"post-tool-types\", ...)", "drift",
  "post-tool-types with stdin lacking hook_event_name: answered as PostToolUse")
f("INV7", "hooks-session", "Claude Code event of a hook word", H+"event.rs:18", [A+"host/hooks.rs:51"],
  "Claude Code event names are known outside the host module.", "#[strum(props(claude = \"SessionStart\"))]", "smell")
f("DUP", "hooks-session", "hook entry timeouts", H+"budgets.rs:91", [A+"host/hooks.rs:54", A+"host/hooks.rs:62"],
  "The pre-tool and post-tool timeouts are repeated as literals; the module doc says coupled numbers are derived, but nothing ties them to the entries table.",
  "const PRE_TOOL_TIMEOUT: Duration = Duration::from_secs(180);  vs  row(\"PreToolUse\", ..., \"pre-tool\", Levels::Both, 180)", "drift")
f("DOC", "hooks-session", "hook entry timeouts", H+"budgets.rs:1", [A+"host/hooks.rs:54"],
  "Doc claims the review budget is derived from the pre-tool entry's timeout; it is derived from a copy.", "//! ... the review budget is the `pre-tool` entry's timeout less a margin.", "smell")
f("DUP", "packs-loading-model", "catalog of a level", H+"runtime/planning.rs:71", [A+"project.rs:108"],
  "The hook re-implements project::catalog; it also cuts load errors to 3 while the CLI reports all.",
  "HookError::Packs(issues.errors().take(3).map(ToString::to_string).collect::<Vec<_>>().join(\"; \"))", "drift")
f("DUP", "documents-config", "forge.yaml and personal file of a level", H+"runtime/planning.rs:85", [A+"project.rs:154"],
  "Config read and parse copied from Loaded::project; refusal rendered differently (Issues::to_string vs refused() lines).",
  "ProjectConfig::parse(catalog, PROJECT_FILE, &b).map_err(|i| HookError::Config(i.to_string()))?", "drift")
f("DUP", "documents-config", "decisions of a level", H+"runtime/planning.rs:108", [A+"project.rs:199"], "Copy of Loaded::decisions.", "Decisions::new(config, personal).map_err(|e| HookError::Config(e.to_string()))", "drift")
f("DUP", "project-facts", "project facts of a level", H+"runtime/planning.rs:119", [A+"project.rs:209"], "Copy of Loaded::facts including the RepoFiles+MemoryFile assembly (repo_files).", "ProjectFacts::gather(catalog, config, self.ctx.registry, self.repo_files(root)?)", "drift")
f("DUP", "conditions-plan", "plan of a level", H+"runtime/planning.rs:142", [A+"project.rs:227"], "Copy of Loaded::plan (adds the recording of tool answers).", "Plan::build(facts, decisions, level, &tools)", "drift")
f("DUP", "tool-resolution-provision", "whether a tool is configured for a unit", H+"runtime/planning.rs:252", [A+"wiring.rs:377", A+"wiring.rs:381"],
  "A second ToolsConfigured with the same answers; project_configures is identical.", "self.specs.get(tool).is_none_or(|s| forge_tools::config::configured(s, self.root, unit_dir))", "drift")
f("DUP", "documents-config", "config note line of an unknown id", H+"runtime/planning.rs:201", [A+"project.rs:186"], "Line format of 07.13 notes written twice.", "format!(\"{file}: {}: {}\", n.pointer, n.message)", "drift")
f("DUP", "servers", "type service started and registered", H+"runtime/types.rs:91", ["crates/forge-services/src/start.rs:163"],
  "SessionStart starts the type service with its own lock/spawn/poll loop instead of forge-services' one lifecycle (Starter): no fingerprint check, no supervision record, no restart limits.",
  "let lock = StartLock::take(&service.place.lock, until, &HOOK_WAITS).ok(); ... world.proc.spawn_detached(&inv)", "drift",
  "a type service of another Forge build still answering: SessionStart registers with it (register() succeeds) where Starter::ensure would replace it")
f("DR10", "servers", "type service started and registered", H+"runtime/types.rs:91", ["crates/forge-services/src/start.rs:163"], "Service lifecycle transitions outside the Service state enum.", "while std::time::Instant::now() < until { if service.client.register(session).is_ok() {", "smell")
f("DUP", "servers", "units and languages whose type service judges files", H+"runtime/types.rs:166", ["crates/forge-model/src/plan.rs:239", "crates/forge-model/src/plan.rs:521"],
  "Which rule-in-unit uses the type service is re-derived (own typecheck-phase test, audience re-filter) beside RuleInUnit::type_tools/Plan::type_units.",
  "e.in_effect() && e.enforcement.runs_phase(Phase::Typecheck) && e.enforcement.tools().contains(&tool)", "drift")
f("DUP", "git-change-turn", "paths a snapshot leaves out", H+"snapshot.rs:19", ["crates/forge-model/src/files.rs:19", H+"snapshot.rs:215"],
  "The snapshot's own exclusion differs from is_forges_own (never part of a change): .forge/ and nested .claude/ are copied into the base; '.claude/worktrees' is repeated in tree().",
  "path.starts_with(\".git/\") || path.starts_with(\".claude/worktrees/\")  vs  NEVER_SOURCES = [\".forge\", \".git\", \".claude\"]", "drift",
  "uncommitted '.forge/rules/x.yaml' or 'pkg/.claude/settings.json': copied into the turn base and hashed into the tree hash, though no run judges them")
f("INV7", "git-change-turn", "paths a snapshot leaves out", H+"snapshot.rs:20", [H+"snapshot.rs:215"], "Claude Code's worktree directory known outside host.", "path.starts_with(\".claude/worktrees/\")", "smell")
f("DUP", "git-change-turn", "paths git status reports", H+"snapshot.rs:48", ["crates/forge-core/src/world/git.rs:210", "crates/forge-check/src/change.rs:261"],
  "Second git-status parser (porcelain v2, submodules ignored) beside GitRepo::status_paths (v1, submodules listed) that forge-check uses for the turn-end change without a base.",
  "\"--porcelain=v2\", ... \"--ignore-submodules=all\"  vs  self.run(&[\"status\", \"--porcelain\", \"-z\", \"--no-renames\", \"--untracked-files=all\"])", "drift",
  "a modified submodule 'vendor/lib': in the Stop change without a base, not in the turn base or tree hash")
f("DUP", "hooks-session", "whether this level is applied", H+"mod.rs:111", [H+"scope.rs:81", H+"decide/events.rs:20"],
  "Three answers: Scope::applied (user level needs the user record), applied_project (project level only), keeps_state (user level always).",
  "scope.project.as_ref().is_some_and(|p| p.applied == Applied::Yes) || scope.level == Level::User", "drift",
  "user-level hook without a user record: the store is locked, loaded and written though the level has no opinion")
f("DOC", "hooks-session", "whether the session store is used here", H+"mod.rs:110", [], "Doc contradicts itself and the code ('whose record exists, or the user level').", "/// Whether the session store is used here: a project or user level whose record exists, or the user level.", "smell")
f("DUP", "paths-files", "scope of a hook process", H+"scope.rs:107", [A+"project.rs:55", "crates/forge-launcher/src/lib.rs:72"],
  "Three ways to find the working repository: hooks (input cwd > CLAUDE_PROJECT_DIR > cwd > '/', root = nearest forge.lock/forge.yaml under the git top), the CLI (CLAUDE_PROJECT_DIR > cwd, root = git top), the launcher (cwd.join(CLAUDE_PROJECT_DIR)).",
  "let root = nearest(&start, &top)?;  vs  world.git.toplevel(&cwd).map_err(|_| AppError::NotInRepository)", "drift",
  "forge.yaml only in /r/sub of git repo /r, no forge.lock: hooks take /r/sub as root (RepoId of /r/sub) while forge apply/check use /r")
f("DUP", "capabilities", "whether a trigger listens to a call", H+"runtime/mod.rs:420", ["crates/forge-capabilities/src/triggers.rs:221"], "Trigger::listens_to re-written as a closure in forge-app.", "t.event == call.event && (t.tools.is_empty() || call.tool.is_some_and(|x| t.tools.iter().any(|y| y == x)))", "drift")
f("DUP", "capabilities", "capability selector state here", H+"runtime/mod.rs:149", [A+"report/sources/machine.rs:65", A+"apply/ask.rs:82"],
  "Selector config+consent state derived again; a config load error is silently treated as no consent.", "let config = SelectorConfig::load(world.home.selector_configuration().as_deref()).ok();", "drift")
f("DUP", "hooks-session", "test file judged by test-edits", H+"runtime/mod.rs:320", ["crates/forge-check/src/functions/tests.rs:236"],
  "The hook decides 'is a test file' by RoleMarker::Tests on the facts; forge-check's test-edits decides by the request's roles or the role's files glob.",
  "if !facts.is_marked(RoleMarker::Tests, path) {  vs  request.roles.get(r.name.as_str()).is_some_and(...) || r.files.is_match(path)", "drift")
f("DR2", "conditions-plan", "enforcement in effect", H+"runtime/mod.rs:328", ["crates/forge-model/src/plan.rs:201"], "in_effect re-written inline.", "!matches!(e.effect, forge_model::Effect::NotInEffect(_)) && runs_test_edits(e.enforcement)", "smell")
f("DR2", "conditions-plan", "rule binding nobody", H+"cache.rs:222", [H+"runtime/mod.rs:324", H+"runtime/types.rs:175", "crates/forge-model/src/plan.rs:407"],
  "Audience::Nobody re-filtered although PlannedRule.units is empty for such rules ('so no run, hook or report needs to filter again').", "let binding = |r: &&forge_model::PlannedRule<'_>| r.binding.audience() != forge_model::Audience::Nobody;", "smell")
f("DUP", "conditions-plan", "enforcement running the test-edits function", H+"cache.rs:310", ["crates/forge-packs/src/load/checks.rs:318", "crates/forge-check/src/functions/mod.rs:56"], "test-edits identified by the literal Builtin::Function{review: true} in three crates.", "function.builtin() == Builtin::Function { review: true }", "drift")
f("DUP", "servers", "kind of a server's tool", H+"cache.rs:75", ["crates/forge-apply/src/desired/mod.rs:44"], "Server read/edit lists kept a second time beside forge-apply's ServerTools.", "pub read: Vec<String>, pub edit: Vec<String>,", "drift")
f("DUP", "servers", "language a type-service tool serves", H+"runtime/types.rs:131", ["crates/forge-check/src/run/jobs.rs:160", "crates/forge-packs/src/model/support.rs:475"], "serve.types.language looked up by hand again.", "Some(catalog.tool(tool)?.serve.as_ref()?.types.as_ref()?.language.clone())", "smell")
f("DUP", "servers", "type service of a unit", H+"runtime/types.rs:42", ["crates/forge-services/src/types/running.rs:29", A+"types.rs:17", A+"pack/judge.rs:90"], "Place::of + TypesClient::new assembled again.", "let place = Place::of(&world.home, &project.root, &ServerName::Types, &world.env.tmpdir()).ok()?;", "smell")
f("DUP", "hooks-session", "Claude Code entrypoint values", H+"mod.rs:51", [H+"review.rs:95"], "'sdk-cli' written twice.", "const PRINT_ENTRYPOINT: &str = \"sdk-cli\";  /  const UNATTENDED: &[&str] = &[\"sdk-cli\", ...]", "drift")
f("INV7", "hooks-session", "session settings from the environment", H+"mod.rs:51", [H+"mod.rs:54", H+"review.rs:95", H+"decide/mod.rs:258"], "Claude Code entrypoints, terminal behaviour and async-hook semantics known outside host.", "const OSC9_TERMINALS: &[&str] = &[\"iTerm.app\", \"WezTerm\"];", "smell")
f("INV7", "report-status", "status line segment", H+"statusline.rs:18", [A+"host/wire.rs:208"], "Claude Code's status line JSON parsed outside the host module.", "v[\"workspace\"][\"current_dir\"].as_str().or_else(|| v[\"cwd\"].as_str())", "smell")
f("INV7", "hooks-session", "terminal notification sequence", H+"decide/events.rs:220", [H+"decide/events.rs:212", H+"review.rs:43", H+"turn.rs:342"], "Claude Code / Claude named in decision texts.", "Terminal::Osc777 => format!(\"\\u{1b}]777;notify;Claude Code;{msg}\\u{7}\")", "smell")
f("INV7", "git-change-turn", "files a call changed", H+"decide/post.rs:50", [H+"decide/mod.rs:1"], "Decision code reads the file system; the module doc says it never touches the world but through Ports.", "Ok(files) => files.into_iter().filter(|f| root.join(f).is_file()).collect(),", "smell")
f("DOC", "git-change-turn", "turn base written with copies", H+"snapshot.rs:97", ["ARCHITECTURE.md:52"], "ARCHITECTURE puts 'bases and turn snapshots' in forge-check; the turn snapshot, tree hash and Bash snapshots live in forge-app.", "pub(crate) fn write_base(git: &GitRepo, st: &Status, bases: &Path, budgets: &Budgets)", "smell")
# smaller dups
f("DUP", "hooks-session", "deny response with a reason", H+"decide/agents.rs:11", [H+"decide/pre.rs:27"], "Two deny helpers.", "Decision::of(Response::Pre(Pre::Deny(reason.to_owned())))", "smell")
f("DUP", "notes-text-output", "texts joined by blank lines", H+"decide/events.rs:231", [H+"decide/events.rs:32", "crates/forge-capabilities/src/triggers.rs:273"], "join_lines and join differ in separator and in dropping blank parts.", "(!parts.is_empty()).then(|| parts.join(\"\\n\"))", "smell")
f("DUP", "notes-text-output", "list with overflow count", H+"review.rs:243", [H+"decide/events.rs:46", A+"catalogue.rs:158", "crates/forge-model/src/plan.rs:161"], "take(max) + '(n more)' written in four places.", "out.push(format!(\"  ({} more)\", files.len() - max));", "smell")
f("DUP", "hooks-session", "whether the plan has a type check", H+"decide/post.rs:19", [H+"decide/post.rs:274", H+"runtime/types.rs:74", H+"runtime/types.rs:80"], "Same predicate four times.", "ctx.ports.plan().is_ok_and(|p| !p.type_units.is_empty())", "smell")
f("DUP", "hooks-session", "id of a call a snapshot collects", H+"decide/pre.rs:240", [H+"decide/post.rs:23"], "snapshot_id re-written inline.", "call.id.as_ref().filter(|_| ctx.snapshotted(call))", "smell")
f("DUP", "hooks-session", "test-edit gate of an edit call", H+"decide/post.rs:78", [H+"decide/pre.rs:186", H+"runtime/mod.rs:323"], "applied_project + repo_path + test_edits covers repeated; Ports::test_edits then gates again on the plan.", "if !ctx.ports.plan().is_ok_and(|plan| plan.test_edits.iter().any(|r| r.at.covers(&path))) {", "smell")
f("DUP", "notes-text-output", "forge-failure note of a failure", H+"mod.rs:124", [H+"decide/mod.rs:465", H+"runtime/effects.rs:19", H+"runtime/mod.rs:376", H+"runtime/mod.rs:431", H+"turn.rs:294", H+"turn.rs:401"], "failed() exists; ForgeFailure notes still built by hand.", "Note::new(NoteKind::ForgeFailure, format!(\"The session store could not be locked: {e}\"))", "smell")
f("DUP", "packs-loading-model", "pack's short name", H+"decide/norms.rs:10", ["crates/forge-core/src/ids.rs:202"], "PackId::last on a String id.", "pack.rsplit('/').next().unwrap_or(pack)", "smell")
f("DUP", "paths-files", "private directory created", H+"store.rs:133", ["crates/forge-capabilities/src/store.rs:119"], "0o700 directory creation in two crates, constants repeated.", "std::fs::DirBuilder::new().recursive(true).mode(PRIVATE_DIR).create(dir)", "smell")
f("DUP", "paths-files", "lines appended to a file", H+"runtime/effects.rs:25", ["crates/forge-capabilities/src/log.rs:91", "crates/forge-core/src/world/debug.rs:16", "crates/forge-services/src/server.rs:129"], "Append-lines written again; this one without a private mode (verdicts log holds tool inputs).", "std::fs::OpenOptions::new().create(true).append(true).open(path)", "smell")
f("DUP", "paths-files", "physical path of a maybe-missing file", H+"runtime/mod.rs:61", ["crates/forge-core/src/world/home.rs:311"], "One-level copy of Home's physically().", "dir.canonicalize().map_or_else(|_| path.to_path_buf(), |d| d.join(name))", "smell")
f("DUP", "paths-files", "modification time of a path", H+"runtime/effects.rs:100", ["crates/forge-model/src/ports.rs:60"], "mtime as Duration since epoch written twice.", ".and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())", "smell")
f("DUP", "git-change-turn", "uncommitted state with blobs", H+"snapshot.rs:84", ["crates/forge-core/src/world/git.rs:277"], "is_file filter done before hash_objects, which filters again.", "let present: Vec<String> = st.dirty.keys().filter(|p| git.root().join(p).is_file())", "smell")
# DR7
f("DR7", "report-status", "rules not enforced and why", H+"runtime/checks.rs:127", ["crates/forge-check/src/run/base.rs:69"], "Matches a note kind to learn why a rule was not enforced.", "RuleRun::Ran(_) => rec.notes.iter().find(|n| n.kind == NoteKind::ForgeFailure)", "smell")
f("DR7", "report-status", "session line of waiting notes", H+"decide/events.rs:95", [], "Filters notes by kind.", "filter(|n| n.kind != forge_core::output::NoteKind::NotApplicable)", "smell")
f("DR7", "report-status", "status line segment", H+"statusline.rs:35", [], "Matches note kinds to compute the status.", "matches!(n.kind, NoteKind::MissingTool | NoteKind::NotEnforced)", "smell")
f("DR7", "hooks-session", "value made once per process", H+"runtime/planning.rs:50", [], "Typed errors flattened to String and re-raised as HookError::Plan.", "cell.get_or_init(|| make().map_err(|e| e.to_string())).as_ref().map_err(|e| HookError::Plan(e.clone()))", "smell")
f("NAME", "apply-writing", "setup edits before a run", H+"runtime/edits.rs:79", [], "A setup write failure is reported as HookError::Plan ('the plan could not be made').", ".map_err(|e| HookError::Plan(format!(\"{file}: {e}\")))", "smell")
# ERR
f("ERR", "hooks-session", "session settings from the environment", H+"mod.rs:61", [], "Invalid FORGE_ASK_REVIEW / FORGE_EDIT_TYPECHECK silently become auto.", "ask_review: env.ask_review().unwrap_or(Forced::Auto),", "defect", "FORGE_ASK_REVIEW=alwyas: asks go to the person, no note")
f("ERR", "hooks-session", "hook process entry", H+"mod.rs:95", [H+"mod.rs:105"], "FORGE_SNAPSHOT_TIMEOUT parse error ignored; notes record failure dropped.", "if let Ok(Some(d)) = world.env.snapshot_timeout() { ... let _ = scope.notes.record(&notes, fixed.now, budgets.notes);", "smell")
f("ERR", "hooks-session", "decide and perform under the store lock", H+"mod.rs:148", [], "A failed second lock is ignored and effects are performed unlocked.", "lock = scope.store.lock().ok();", "smell")
f("ERR", "report-status", "notes read from the notes file", H+"notes.rs:65", [H+"notes.rs:58", H+"notes.rs:85"], "Unreadable notes file reads as no notes, is overwritten by record, and take ignores a failed remove.", "self.stored().unwrap_or_default()  /  let _ = std::fs::remove_file(&self.file);", "smell")
f("ERR", "project-facts", "whether a path is excluded from collection", H+"runtime/mod.rs:460", [H+"runtime/mod.rs:197", H+"runtime/mod.rs:201", H+"runtime/mod.rs:246"], "Facts/models failures become defaults (not excluded, no role, role empty, changes).", "self.planning.facts().is_ok_and(|f| f.is_marked(RoleMarker::Excluded, path))", "smell")
f("ERR", "tool-resolution-provision", "launcher directories of exposed tools", H+"runtime/mod.rs:512", [], "A launcher write failure drops the tool from PATH with no note.", ".filter_map(|(id, t)| crate::exec::write_launchers(&home.launch_dir(&id), forge, &t.tool, &t.names).ok())", "smell")
f("ERR", "capabilities", "embedded capability triggers", H+"runtime/mod.rs:113", [], "Embedded triggers that fail to load turn capabilities off silently.", "self.triggers.get_or_init(|| Triggers::embedded().ok()).as_ref()", "smell")
f("ERR", "git-change-turn", "files the turn created and changed", H+"decide/ask.rs:12", [], "Status failure gives the reviewer '(none)' lists with no note.", "let Ok(now) = ctx.ports.status() else { return (Vec::new(), Vec::new()); };", "smell")
f("ERR", "guard-commands", "policies' answer on a call", H+"decide/pre.rs:155", [H+"runtime/planning.rs:235"], "A server refusal or a policy whose id does not parse is dropped silently.", "&& let Ok(id) = ToolId::parse(&s.tool)", "smell")
f("ERR", "servers", "base copy written for a check", H+"runtime/types.rs:159", [], "A failed base copy means no base: every type error of the file reads as new.", "private_dir(at.parent()?).ok()?; std::fs::write(&at, bytes).ok().map(|()| at)", "smell")
f("ERR", "state-cache", "file outside the repository mirrored", H+"store.rs:346", [], "Copy failure silently NotCopied: the file is then judged as a whole.", "let copied = private_dir(&dir).is_ok() && std::fs::read(path).is_ok_and(...)", "smell")
# COMPAT / DEAD
f("COMPAT", "state-cache", "turn lifecycle state", H+"turn.rs:125", [H+"turn.rs:141", H+"turn.rs:144", H+"cache.rs:153", H+"cache.rs:156", H+"notes.rs:23"], "serde(default) on stored fields only lets files of an older Forge load.", "#[serde(default)] pub last: LastStop,", "smell")
f("COMPAT", "report-status", "notes read from the notes file", H+"notes.rs:68", [], "Unknown note kinds (another Forge version's) skipped.", "let kind: NoteKind = s.kind.parse().ok()?;", "smell")
f("DEAD", "hooks-session", "session failures", H+"error.rs:48", [], "HookError::Repository is never constructed.", "Repository { root: PathBuf, source: std::io::Error }", "smell")
f("DEAD", "git-change-turn", "last outcome at Stop", H+"turn.rs:98", [H+"turn.rs:410"], "StopOutcome::Failed.shown is written and never read.", "Failed { shown: String }", "smell")
# DR4 / DR3 / DR6
f("DR4", "ecosystems", "environment activation exports and context lines", H+"decide/mod.rs:124", [H+"decide/events.rs:65"], "bool for EnvFile.", "pub(crate) fn lines(&self, given: bool)", "smell")
f("DR4", "git-change-turn", "working tree as a git tree", H+"snapshot.rs:203", [H+"runtime/mod.rs:281"], "Fresh enum turned back into a bool.", "pub(crate) fn tree(&self, key: &str, fresh: bool, limit: Duration)", "smell")
f("DR4", "git-change-turn", "turn transition at Stop", H+"turn.rs:379", [], "Option<Option<String>> carries 'settled, with or without a note'.", "Some(StopOutcome::Failed { .. }) => Some(Some(SHOWN_ONCE.to_owned())),", "smell")
f("DR4", "hooks-session", "inputs of one decision", H+"decide/mod.rs:401", [], "reviewer: bool for the caller's role.", "pub reviewer: bool,", "smell")
f("DR4", "state-cache", "plan cache file of a level", H+"cache.rs:406", [H+"runtime/planning.rs:163"], "Level passed as text.", "pub(crate) fn in_dir(dir: &Path, level: &str)", "smell")
f("DR3", "hooks-session", "whether the store stays locked while deciding", H+"event.rs:67", [], "Inline matches! on event names, not a cell of the event table.", "!matches!(self, EventName::PostTool | EventName::PostToolTypes | EventName::Stop | EventName::SessionStart)", "smell")
f("DR10", "hooks-session", "reviewer answer transition", H+"decide/agents.rs:39", [H+"decide/agents.rs:122", H+"decide/agents.rs:137"], "Review transitions are built in four functions; no one transition function.", "let closing = Review { state: ReviewState::Closing { agent: agent.clone() }, ..review.clone() };", "smell")
f("DR6", "hooks-session", "files a call changed once collected", H+"runtime/mod.rs:361", [H+"runtime/types.rs:96", H+"snapshot.rs:214"], "Time read with Instant::now outside the Clock port.", "let until = std::time::Instant::now() + self.budgets.post_tool_wait;", "smell")
f("DR6", "hooks-session", "whether Claude Code streams input", H+"runtime/mod.rs:384", [], "Process tree read directly.", "let mut pid = std::os::unix::process::parent_id();", "smell")
# LIT
f("LIT", "git-change-turn", "files added or modified between trees", H+"snapshot.rs:236", [H+"snapshot.rs:98", H+"snapshot.rs:144"], "Bare 30 s timeout, 16-char base id, 7-char short hash.", "Duration::from_secs(30)", "smell")
f("LIT", "servers", "hook waits on the type service", H+"runtime/types.rs:30", ["crates/forge-services/src/policy.rs:55", H+"runtime/mod.rs:52"], "Waits and poll numbers outside Budgets/WAITS.", "Waits { ping: Duration::from_millis(300), question: Duration::from_secs(2), ..WAITS }", "smell")
f("LIT", "report-status", "session line of waiting notes", H+"decide/events.rs:97", [H+"runtime/planning.rs:79"], "take(2) notes and take(3) load errors not in Budgets.", "for n in waiting.iter().take(2) {", "smell")
f("LIT", "guard-commands", "policies' answer on a call", H+"decide/pre.rs:143", [], "Seconds to milliseconds by a bare 1000.", "Moment(ctx.fixed.now.saturating_mul(1000))", "smell")
f("LIT", "state-cache", ".forge directories that are Forge's outputs", H+"cache.rs:26", [H+"cache.rs:372"], "Output dir names and '.forge' literals; forge-apply owns where its outputs go.", "const OUTPUT_DIRS: &[&str] = &[\"tools\", \"personal\"];", "smell")
f("LIT", "state-cache", "notes file of a level", H+"notes.rs:16", [H+"store.rs:168", H+"runtime/types.rs:33", H+"cache.rs:407"], "State file and directory names decided in forge-app while forge-core owns the state paths.", "const FILE: &str = \"hooks.json\";", "smell")
f("KNOB", "hooks-session", "Bash snapshot budget", H+"mod.rs:95", ["crates/forge-tests/tests/forge/s09_session/pre_tool.rs:206"], "FORGE_SNAPSHOT_TIMEOUT is spec'd (11) but only a test sets it (to 0).", "budgets.bash_snapshot = d;", "smell")
# SIZE
f("SIZE", "state-cache", "session plan summary of a plan", H+"cache.rs:205", [], "80 lines building ten fields inline.", "pub(crate) fn of<'c>(plan: &Plan<'_, 'c>, catalog: &'c Catalog) -> SessionPlan {", "smell")
f("SIZE", "git-change-turn", "turn transition at Stop", H+"turn.rs:363", [], "76 lines, nested matches.", "pub(crate) fn on_stop(", "smell")
f("SIZE", "hooks-session", "PostToolUse decision", H+"decide/post.rs:169", [], "62 lines.", "pub(super) fn post_tool(ctx: &Ctx<'_>, call: &Call, ended: Ended) -> Decision {", "smell")
f("SIZE", "hooks-session", "one effect performed", H+"runtime/effects.rs:37", [], "62 lines.", "fn perform_one(live: &Live<'_>, effect: Effect, notes: &mut Vec<Note>)", "smell")
f("SIZE", "state-cache", "session plan from cache or planned", H+"runtime/planning.rs:158", [], "54 lines with nested closures.", "pub(crate) fn session(&self) -> Result<&'a SessionPlan, HookError> {", "smell")
# NAME / VIS
f("NAME", "hooks-session", "what an ask is about", H+"review.rs:23", [H+"runtime/checks.rs:19", H+"decide/mod.rs:442", H+"response.rs:32", H+"store.rs:67", H+"cache.rs:325"], "Names reused for other things: Asked x2, Decision vs forge_guard::Decision, Verdict vs forge_guard::Verdict, BehaviourCounts alias vs trait, Inputs vs forge_packs::Inputs.", "use forge_guard::{..., Decision as Kind, ...}", "smell")
f("VIS", "hooks-session", "hook public surface", H+"mod.rs:32", [], "Budgets, TextCap, Settings, EnvFile, Rewake, Terminal, HookError, EventName, NoteStore, Attendance are pub; only run, statusline, Level, Emitted are used outside forge-app.", "pub use crate::hook::budgets::{Budgets, TextCap};", "smell")
with open('../p01.findings.jsonl', 'w') as fh:
    for o in L:
        fh.write(json.dumps(o, ensure_ascii=False) + "\n")
print(len(L))
