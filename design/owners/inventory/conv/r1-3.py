import json
C=[]
def c(concept, impls, what, sev): C.append({"concept":concept,"implementations":impls,"what":what,"severity":sev})

c("state directory of the user level",
 ["crates/forge-core/src/world/home.rs:239 Home::level_state_dir(None) -> <state>/user/ (owner; hooks: notes, plan cache, sessions, verdicts)",
  "crates/forge-app/src/project.rs:70,129 RepoId::of_physical_path(&claude) -> <state>/<sha(~/.claude)>/ (copy, used as Loaded.repo at Target::User)",
  "crates/forge-app/src/status.rs:46 NoteStore::of(home, Some(&loaded.repo)) (copy consumer)",
  "crates/forge-app/src/apply/mod.rs:234 NoteStore::of(home, Some(&a.loaded.repo)).take() (copy consumer)",
  "crates/forge-app/src/report/sources/machine.rs:74 CapabilityLog::new(home, &loaded.repo) (copy consumer)",
  "crates/forge-app/src/check.rs:258 repo_state_dir(self.repo) (copy consumer: runs/ and rules/ at user level)"],
 "DUP+DR9 DIFFERENCE: two answers to 'where the user level keeps its state'. Hooks outside a project record notes in <state>/user/notes/hooks.json (scope.rs:130 NoteStore::of(home, None)); `forge status --user` and `forge apply --user` read/take <state>/<sha256(~/.claude) 16 hex>/notes/hooks.json, which no hook writes. Input: a user-level hook outside any repository records a ForgeFailure note; `forge status --user` never shows it and `apply --user` never clears it. Also of_physical_path(&claude) hashes the non-canonical CLAUDE_CONFIG_DIR while RepoId::of_root canonicalizes.",
 "defect")

c("project root of the current call (the repository a state id is keyed on)",
 ["crates/forge-app/src/hook/scope.rs:95-123 nearest(): nearest dir holding forge.lock, else forge.yaml, up to git toplevel, canonicalized (hooks)",
  "crates/forge-app/src/project.rs:55 repository(): git toplevel of CLAUDE_PROJECT_DIR/cwd (commands, exec, activate)",
  "crates/forge-launcher/src/pin.rs:73 find_lock(): nearest forge.lock walking up until a dir with `.git` exists (launcher)",
  "crates/forge-services/src/server.rs:79 Place::of RepoId::of_root(root) (consumer)"],
 "DUP DIFFERENCE: three deciders of the project root, so three RepoIds for the same repository. Input: a monorepo whose forge.yaml/forge.lock lives in sub/ (git toplevel above it). Hooks key session store, notes, plan cache, memory and machine record on sha(<top>/sub); `forge apply`/`status`/`exec`/`activate` key them on sha(<top>): the machine record apply writes is not the one hooks read for `applied`, notes recorded by hooks are never shown by `forge status`, launch.json's plan_key never matches. Also hooks prefer a forge.lock anywhere above over a nearer forge.yaml (find_map over PROJECT_FILES), while the launcher ignores forge.yaml entirely.",
 "defect")

c("whether a level is applied (its record exists)",
 ["crates/forge-apply/src/record.rs:356-390 Record::read -> Stores (owner: reads and validates both stores)",
  "crates/forge-app/src/hook/scope.rs:117 root.join(SHARED_RECORD).is_file() || machine_record.is_file() (copy)",
  "crates/forge-app/src/hook/scope.rs:124-126 claude_config_dir().join(USER_RECORD).is_file() (copy)",
  "crates/forge-app/src/hook/mod.rs:111 keeps_state (delegate)"],
 "DUP+DR9: the hook decides 'applied' from bare file existence; Record::read decides it from a parsed record. Input: an empty or refused forge.lock (Record::read -> Err Refused/Unreadable) counts as applied for every hook, which then plans policies from a record apply refuses. Design rule 9: a file's existence never carries meaning by itself.",
 "drift")

c("layout of the state root (paths under <state>/<repo-id>/)",
 ["crates/forge-core/src/world/home.rs:229-300 Home (owner: 'laid out exactly as spec 12's Formats tables say')",
  "crates/forge-app/src/exec.rs:44 repo_state_dir.join(\"launch.json\") (copy)",
  "crates/forge-app/src/activate.rs:109 repo_state_dir.join(\"activation.json\") (copy)",
  "crates/forge-app/src/exec.rs:68 plan_cache_dir.join(\"project.json\") (copy of PlanCache::in_dir naming)",
  "crates/forge-tools/src/provision.rs:408,423 repo_state_dir.join(\"tools\").join(\"failures.json\") and .failures.lock (copy)",
  "crates/forge-check/src/scratch.rs:16 repo_state.join(\"runs\").join(id) (copy)",
  "crates/forge-check/src/run.rs:205 repo_state.join(\"rules\") (copy)",
  "crates/forge-services/src/server.rs:91-92 state.join(\"<stem>.starting\"), state.join(\"<stem>.supervision.json\") (copy)",
  "crates/forge-core/src/world/git.rs:57 facts_dir().join(\"git-exe\") (copy)",
  "crates/forge-tools/src/versions.rs:18,71 facts_dir().join(\"tool-versions.json\") (copy)",
  "crates/forge-app/src/hook/notes.rs:16,46 notes_dir.join(\"hooks.json\") (copy)",
  "crates/forge-app/src/remove.rs:40 d.path().join(\"record.toml\") (copy of Home::machine_record)",
  "crates/forge-app/src/pack/files.rs:68-70 deletes repo state entries except names starting with TYPES_STEM (copy: knows server file naming by prefix)"],
 "DUP+DR9: Home claims to own the state layout but a dozen paths under it are joined by hand in 8 crates/modules; nothing keeps them in step with spec 12. remove.rs:40 re-derives 'record.toml'; pack/files.rs keeps anything whose name starts with \"types\" (a rule state dir or a future file named types* survives the per-case reset). spec 12's State root table lists none of launch.json, activation.json, memory, facts/git-exe, tools/.failures.lock (DOC).",
 "drift")

c("layout of the cache root",
 ["crates/forge-core/src/world/home.rs:186-225 Home (owner)",
  "crates/forge-tools/src/provision.rs:39 MARKER \".forge-installed\" (copy of marker name)",
  "crates/forge-app/src/pack/install.rs:164 INSTALLED_MARKER \".forge-installed\" (copy)",
  "spec/12-distribution.md:184-196 Cache root table omits launch/ (DOC)"],
 "DUP+DOC: the install-complete marker name is defined twice (tools/<tool>/<v>/ and test-projects/<hash>/); Home::launch_root (`launch/`) exists in code but not in spec 12's cache table.",
 "drift")

c("layout of a session store (paths under sessions/<session>/)",
 ["crates/forge-app/src/hook/store.rs:166-197 SessionStore::bases_dir/mirror_dir/bash_dir/lock/Item (owner)",
  "crates/forge-app/src/hook/store.rs:311,328,365 bash_dir().join(\"{id}.index\") twice (copy within owner)",
  "crates/forge-app/src/hook/snapshot.rs:206 self.dir.join(\"{key}.index\"), :192,204 dir.join(\"objects\") (copy)",
  "crates/forge-app/src/hook/turn.rs:63-64 bases.join(id).join(\"files\").join(path) (copy)",
  "crates/forge-app/src/hook/snapshot.rs:99-100 bases.join(id).join(\"files\") (copy)",
  "crates/forge-app/src/hook/runtime/types.rs:33,205 store.dir().join(COPIES=\"types\").join(pid) (copy)",
  "crates/forge-app/src/hook/runtime/effects.rs:47 bases_dir().join(id) (copy)"],
 "DUP: the session store's file layout is built in four modules: the Bash index name `<id>.index` in three places, the turn base copy path `bases/<id>/files/` in two (writer snapshot.rs, reader turn.rs), and a per-process `types/<pid>/` copies dir outside SessionStore. A rename in one place silently orphans files the sweep never matches.",
 "drift")

c("reader and writer of a JSON state file (missing = default, private, atomic)",
 ["crates/forge-app/src/hook/store.rs:139-153 write_json/read_json (owner for session store, notes, plan cache, launch.json, activation.json)",
  "crates/forge-tools/src/provision.rs:412-437 failures()/remember (copy: unreadable->empty, write_atomic without private mode)",
  "crates/forge-tools/src/versions.rs:77-146 VersionCache load/save (copy: unreadable->empty, errors dropped)",
  "crates/forge-services/src/start.rs:59-73 load_record/save_record (copy: unreadable->'never started')",
  "crates/forge-model/src/ports.rs:100-119 MemoryFile recall/keep (copy: own aside+rename instead of forge_core::fs::write_atomic)",
  "crates/forge-app/src/exec.rs:67-71 plan_key reads project.json as serde_json::Value (second reader of the PlanCache format)"],
 "DUP+DR9 ('one reader per on-disk format', 'state has one type and one owner') + ERR: six hand-rolled JSON state readers/writers with three different failure policies: read_json errors on corrupt JSON, the others turn corruption into a default silently (provision.rs:413, versions.rs:79, start.rs:60-63, ports.rs:102). MemoryFile re-implements the atomic write (`.memory.<pid>` + rename, no fsync) beside forge_core::fs::write_atomic. exec.rs:69 plan_key reads only the `key` field of the plan cache through an untyped Value, and the file name 'project.json' duplicates PlanCache::in_dir(..., \"project\").",
 "drift")

c("permissions of state files and directories (private 0700/0600)",
 ["crates/forge-app/src/hook/store.rs:129-136 PRIVATE_DIR/PRIVATE_FILE + private_dir (owner for session store)",
  "crates/forge-capabilities/src/store.rs:20-22,119-122 DIR_MODE/FILE_MODE (copy)",
  "crates/forge-capabilities/src/log.rs:17,88-91 FILE_MODE 0o600, dir via create_dir_all default mode (copy, partial)",
  "crates/forge-app/src/hook/runtime/effects.rs:25-35 append() for verdicts.log and CLAUDE_ENV_FILE: default umask mode (difference)",
  "crates/forge-services/src/server.rs:125-130 append() for server logs: default umask mode (difference)",
  "crates/forge-tools/src/provision.rs:432 failures.json via write_atomic (Mode::Keep, umask) (difference)",
  "crates/forge-tools/src/versions.rs:144, crates/forge-model/src/ports.rs:112, crates/forge-services/src/start.rs:72 (umask) (difference)"],
 "DUP+LIT DIFFERENCE: the private mode of state is decided in three modules with their own constants, and most state writers ignore it. Input: umask 022. sessions/* files are 0600 in 0700 dirs, but verdicts.log (holds tool inputs and reviewer reasons), capabilities.log's directory, <server>.log, memory, failures.json and tool-versions.json are world-readable (0644/0755). No single owner decides the mode of a state file.",
 "defect")

c("appending lines to a state log",
 ["crates/forge-capabilities/src/log.rs:82-94 CapabilityLog::append (owner of capabilities.log, 0600)",
  "crates/forge-app/src/hook/runtime/effects.rs:25-35 append() (copy: verdicts.log, CLAUDE_ENV_FILE)",
  "crates/forge-services/src/server.rs:125-130 append() + Log (copy: server logs, errors swallowed)",
  "crates/forge-app/src/hook/decide/agents.rs:43-50 verdict line format built in decide code (local owner of verdicts.log format, no reader)"],
 "DUP: three appenders of a line log under the state root with different modes, error handling (server.rs:127 `let _ = create_dir_all`, open failure -> None, writes dropped) and format ownership: capabilities.log has a typed LogEntry and a reader; verdicts.log's format is a format! string in decision code with no type. spec 12 places verdicts.log under <repo-id>/ while Home::verdicts_log also writes user/verdicts.log (DOC).",
 "drift")

c("exclusive lock on a state or cache file",
 ["crates/forge-core/src/release.rs:41-46 lock_file (owner helper: tool and Forge release locks)",
  "crates/forge-app/src/hook/store.rs:182-193 SessionStore::lock (copy: own OpenOptions, blocking lock)",
  "crates/forge-services/src/lock.rs:17-39 StartLock::take (copy: try_lock polling with Instant::now)",
  "crates/forge-tools/src/provision.rs:423-428 File::create(.failures.lock) + lock (copy, failure silently skips the update)",
  "crates/forge-app/src/pack/install.rs:131-132 in-process Mutex only for test-projects/<hash>/ (difference)"],
 "DUP DIFFERENCE: five lock implementations. test-projects/<hash>/ under the shared cache root is guarded only by a Mutex inside one process: two concurrent `forge pack test` processes needing the same manifests both see no marker, and one runs remove_dir_all(project) (install.rs:135) while the other installs into it. Tool installs in the same cache use a file lock (provision.rs:472).",
 "defect")

c("install lifecycle of a cache directory (absent, incomplete, installed, failed)",
 ["crates/forge-tools/src/provision.rs:98-115,397-405,440-489 InstallState + state() + ensure() (owner for tool pins: file lock, stage+rename or marker)",
  "crates/forge-launcher/src/download.rs:76-121 download/background_download/fill (copy: complete = is_executable(dest))",
  "crates/forge-app/src/pack/install.rs:106-162 install() (copy: complete = marker exists, built in place, no failure memory)",
  "crates/forge-app/src/self_update.rs:86-88 copy + rename of the installed binary (copy)"],
 "DUP+DR10: 'Install' is named a lifecycle by design rule 10 but has no state enum with one transition function: provision computes InstallState on the fly, and the launcher and pack test each re-decide completeness by their own marker (executable bit, `.forge-installed` existence: DR9 file existence carrying meaning). test-projects installs build in place (remove_dir_all then install), so a killed install leaves a dir without marker that is wiped next time, unlike tools which stage then rename.",
 "drift")

c("concurrent update of a shared state file (read-modify-write discipline)",
 ["crates/forge-app/src/hook/store.rs:208-216 SessionStore::update under the session lock (owner discipline)",
  "crates/forge-app/src/hook/notes.rs:81-103 NoteStore::record (copy: no lock; called after the session lock is dropped, hook/mod.rs:104-106)",
  "crates/forge-app/src/hook/notes.rs:56-60 NoteStore::take read then remove_file (copy: no lock)",
  "crates/forge-tools/src/versions.rs:137-146 VersionCache::save (copy: whole-file overwrite, no lock)",
  "crates/forge-services/src/start.rs:127-147 Starter::ensure load_record before StartLock, save_record after (copy: no lock)",
  "crates/forge-app/src/exec.rs:46-62, crates/forge-app/src/activate.rs:111-118 launch.json/activation.json (copy: no lock)"],
 "DUP DIFFERENCE: only the session store serialises its read-modify-write. Input: two sessions (or a main agent and a subagent's hooks) in one repository each record a note at the same moment: both read hooks.json, each writes its own list, one note is lost; `forge status` taking the notes while a hook records loses the hook's note (read, then remove_file). Two starters of the type service each load the supervision record before the start lock and save after: restarts and GaveUp written by one are overwritten by the other, so restart_limit (06.114) can be bypassed.",
 "defect")

c("turn held in the session store while a hook decides",
 ["crates/forge-app/src/hook/mod.rs:116-157 answer(): lock while deciding only when locks_while_deciding (owner)",
  "crates/forge-app/src/hook/event.rs:66-68 locks_while_deciding excludes PostTool, PostToolTypes, Stop, SessionStart",
  "crates/forge-app/src/hook/decide/stop.rs:38 Effect::SetTurn(whole turn decided from the unlocked read)",
  "crates/forge-app/src/hook/runtime/effects.rs:43-45,83 SetTurn replaces the turn; Advice/Catalogues/Approve update it in place"],
 "DR10 + lost update: Stop decides on a SessionState read without the lock and then writes the whole Turn (SetTurn). Input: a PostToolTypes (or PostTool) hook of the same session performs Effect::Advice or Effect::Catalogues between Stop's read and Stop's write: Stop's SetTurn overwrites the turn and the advice ledger / catalogues given are lost, so the same advice is shown again or a catalogue is re-given. The turn has two write modes (replace and in-place update) instead of one transition.",
 "defect")

c("the turn's transitions",
 ["crates/forge-app/src/hook/turn.rs:269-298 on_person_prompt (owner)",
  "crates/forge-app/src/hook/turn.rs:363-438 on_stop (owner)",
  "crates/forge-app/src/hook/turn.rs:219-245 with_approved/with_advice/with_catalogues (more transitions)",
  "crates/forge-app/src/hook/runtime/effects.rs:43-45,83 SetTurn vs update_turn (glue)"],
 "DR10: the Turn lifecycle has two transition functions plus three in-place mutators applied by effects; NoSnapshot (turn.rs:292-295) moves to Turn::None and drops the earlier base from the turn, so its bases/<id>/ copies are never removed by DropBase (events.rs:151 only drops `replaced` of an Opened step) and stay until the 7-day session sweep (09.36 says the earlier base is kept, yet nothing references it afterwards).",
 "drift")

c("the review lifecycle's transitions",
 ["crates/forge-app/src/hook/review.rs:116-141 ReviewState (owner of the type, no transition function)",
  "crates/forge-app/src/hook/decide/ask.rs:89 -> Waiting (copy transition)",
  "crates/forge-app/src/hook/decide/agents.rs:53 Running -> Closing (copy transition)",
  "crates/forge-app/src/hook/decide/agents.rs:63-64,68 Running -> Running{refused+1} / removed (copy transition)",
  "crates/forge-app/src/hook/decide/agents.rs:119-123 Waiting -> Running (copy transition)",
  "crates/forge-app/src/hook/decide/agents.rs:137 Closing -> removed (copy transition)",
  "crates/forge-app/src/hook/runtime/effects.rs:61-72 ReviewChange Add/Set/Remove applied (glue)"],
 "DR10: 'Review' is a lifecycle by design rule 10 and review.rs's doc says 'the review lifecycle as one state enum', but there is no transition function: five sites in two decide modules build next states inline, and over_budget is checked separately (agents.rs:80-83).",
 "drift")

c("the service (supervision) lifecycle's transitions and record writers",
 ["crates/forge-services/src/lifecycle.rs:131-179 Supervisor::step (owner)",
  "crates/forge-services/src/start.rs:76-78 save_ended writes Supervisor::new (Absent, no restarts, no notes) (copy transition)",
  "crates/forge-services/src/types/service/host.rs:97 save_ended on server exit (consumer)",
  "crates/forge-services/src/start.rs:204-212 status(): Ready|Starting -> Absent when not answering (copy transition)",
  "crates/forge-services/src/start.rs:139-142 ensure(): picks Exited vs StartRequested from sup.state (glue)"],
 "DR10 DUP DIFFERENCE: the server process resets its supervision record outside step. Input: the type service gave up (GaveUp after restart_limit) or restarted twice, then a new instance runs and stops idle: save_ended overwrites the record with Absent and empty restarts/notes, so the restart window and the notes forge status shows (06.118) are erased and the next starter starts it again. status() re-derives a state the transition function never produces.",
 "drift")

c("launcher script of a tool (a #!/bin/sh exec wrapper)",
 ["crates/forge-app/src/exec.rs:92-109 write_launchers (atomic, 0755, own quoting closure)",
  "crates/forge-check/src/exec/shell.rs:243-252 launcher (non-atomic fs::write then chmod, forge_core::shell::join)",
  "crates/forge-tools/src/provision.rs:585-596 launch script in an install dir (non-atomic, forge_core::shell::quote)"],
 "DUP: three writers of the same shape of executable file under the cache/state/scratch with three quoting paths and two write disciplines; a launcher read while being written by fs::write (shell.rs, provision.rs) can be executed half-written by a concurrent run.",
 "drift")

c("scratch directory name of a job in a run",
 ["crates/forge-check/src/exec/action/tool.rs:95-101 call_dir: calls/<rule '/'->'-'>-<unit '/'->'-'>-<tool>-<op>",
  "crates/forge-check/src/exec/action/code.rs:140-146 calls/<rule '/'->'-'>-<unit '/'->'-'> (copy, create error swallowed)",
  "crates/forge-check/src/exec/shell.rs:233 bin/<unit '/'->'-'> (copy)"],
 "DUP DIFFERENCE: the per-job scratch name is built three times with a lossy '/'->'-' encoding. Input: units `pkg/a` and `pkg-a` in one repository, same rule: both jobs get calls/<rule>-pkg-a-<tool>-<op> (and bin/pkg-a), so concurrent jobs write each other's report and launchers. code.rs:149 `let _ = create_dir_all` (ERR).",
 "defect")

c("cleanup of run and rule state directories",
 ["crates/forge-check/src/scratch.rs:27-31 Scratch Drop removes runs/<id>/ (owner)",
  "crates/forge-app/src/hook/runtime/effects.rs:117-141 sweep(): sessions and bash only",
  "crates/forge-app/src/hook/runtime/types.rs:146-154 Copies Drop (copy of the RAII scratch pattern)"],
 "DR9 drift: scratch.rs says 'what a failed removal leaves is the next cleanup's' but no cleanup of <repo-id>/runs/ exists: a hook killed by Claude Code's hook timeout (SIGKILL, no Drop) leaves runs/<pid>-<nanos>/ forever; <repo-id>/rules/<rule>/ of a rule no longer active is never pruned.",
 "drift")

c("on-disk format of the shared record (forge.lock)",
 ["crates/forge-apply/src/record.rs:150-390 Wire + read_store/render_store (owner: 'Read and written only here')",
  "crates/forge-launcher/src/pin.rs:13,87-111 LOCK_FILE + read_pin line scanner (copy)",
  "crates/forge-apply/src/place.rs:225 SHARED_RECORD (owner of the name)"],
 "DUP+DR9 ('one reader per on-disk format'): the launcher re-parses the record's first key by hand, justified as a 'different contract' in its doc; LOCK_FILE re-declares SHARED_RECORD. The two readers disagree: render_store writes `forge` via toml serialisation (record HEADER comment first), pin_value accepts single quotes, BOM and trailing comments that toml::from_str with deny_unknown_fields treats differently; nothing ties them.",
 "drift")

c("classification of a record read failure",
 ["crates/forge-apply/src/record.rs:364-372 read_store: message.starts_with(\"unknown field\") -> Refused else Unreadable"],
 "DR7 (never match on message text): whether a record is Refused (10.56) or Unreadable (10.55) is decided by the text of toml's error message; a toml crate wording change silently moves records between the two exits/messages.",
 "smell")

c("compatibility defaults on persisted state",
 ["crates/forge-app/src/hook/cache.rs:153-157 #[serde(default)] trace, tool_configs",
  "crates/forge-app/src/hook/turn.rs:125,141,144 #[serde(default)] last, approved, catalogues",
  "crates/forge-app/src/hook/notes.rs:23,26-28,54-55,68 #[serde(default)] about/next; unknown kind left out",
  "crates/forge-services/src/lifecycle.rs:100,105 #[serde(default)] restarts, notes",
  "crates/forge-model/src/memory.rs:64-65 #[serde(default)] Seen.lines",
  "crates/forge-tools/src/provision/path.rs:34-37 'a link or a file an earlier layout left gives way'"],
 "COMPAT: serde defaults on exactly the fields added later to state Forge writes itself, and code reading files 'an earlier layout left', exist only to read state written by older Forge versions (plan cache and memory are already keyed on FORGE_VERSION, so there it is dead). Forbidden by invariant 8 / 'no backward compat'.",
 "smell")

c("whether a path is one of Forge's records or state",
 ["crates/forge-core/src/world/home.rs:157-165 Home::contains (owner: lexical and physical)",
  "crates/forge-app/src/hook/runtime/mod.rs:463-484 Live::internal: records by exact PathBuf equality (copy, lexical only)",
  "crates/forge-apply/src/place.rs:155-210 Bases::shared_record/machine_record (owner of record places)"],
 "DUP DIFFERENCE: internal() rebuilds the record list by hand and compares lexically, while Home::contains also resolves links. Input (macOS): repository at /tmp/r (a link to /private/tmp/r); scope root is canonical (/private/tmp/r) but the call's path is normalised from the raw cwd (events.rs:169-172): `Write /tmp/r/forge.lock` gives Internal::No, so the internals refusal (09.42) lets the agent change the shared record. The same raw-cwd vs canonical-root split makes repo_path() return None for every file in such a repository.",
 "defect")

c("loading a level's inputs (catalog, forge.yaml, personal file, facts, plan)",
 ["crates/forge-app/src/project.rs:104-238 catalog/Loaded::load/project/facts/plan (owner for commands)",
  "crates/forge-app/src/hook/runtime/planning.rs:69-160 Planning::catalog/configs/decisions/facts/plan (copy for hooks)",
  "crates/forge-app/src/wiring.rs:362-384 ToolsConfigured (owner)",
  "crates/forge-app/src/hook/runtime/planning.rs:242-268 ToolsConfigured (copy, adds recording)"],
 "DUP: hooks re-implement the whole load of forge.yaml, the personal file, the memory file and the plan, with different error rendering (commands: every issue, AppError::Config lines; hooks: first 3 issues joined, LIT 3 at planning.rs:78) and a second ToolsConfigured. The plan-cache freshness relies on the two agreeing.",
 "drift")

c("Forge's directory in a repository (.forge/) and its output subdirectories",
 ["crates/forge-apply/src/write.rs:114 FORGE_DIR (owner-ish)",
  "crates/forge-packs/src/source.rs:86 repo_root.join(\".forge\") (copy)",
  "crates/forge-app/src/project.rs:24 PERSONAL_FILE \".forge/personal/forge.yaml\", :110 r.join(\".forge\") (copy)",
  "crates/forge-app/src/hook/cache.rs:26,372 OUTPUT_DIRS [\"tools\",\"personal\"], root.join(\".forge\") (copy)",
  "crates/forge-app/src/hook/runtime/planning.rs:74, crates/forge-app/src/pack/mod.rs:35 join(\".forge\") (copy)"],
 "DUP+LIT: `.forge` is spelled in six places and which of its subdirectories are Forge outputs (not plan inputs) is a literal list in the hook cache. A new output dir written by apply under .forge/ invalidates the plan cache on every apply until OUTPUT_DIRS is edited by hand.",
 "drift")

c("plan-cache key the launches and activations are kept for",
 ["crates/forge-app/src/hook/cache.rs:364-436 fingerprint/PlanCache (owner)",
  "crates/forge-app/src/exec.rs:67-71 plan_key (copy reader)",
  "crates/forge-app/src/activate.rs:110-113 uses plan_key (consumer)"],
 "DUP DIFFERENCE: `forge exec` and `forge activate` key their kept state on the plan cache file's `key` field read raw; when no hook has written the plan yet (or it is stale) plan_key returns \"\" and a launch kept under \"\" is reused across plans; after a forge.yaml change the plan file still holds the old key until a hook re-plans, so launch.json/activation.json keep the stale launch although the plan changed.",
 "drift")

c("identity of a file (has it changed since kept?)",
 ["crates/forge-model/src/memory.rs:20-31 + ports.rs:56-73 Identity (len, mtime ns, ctime ns, inode, mode) (owner for repository files)",
  "crates/forge-tools/src/versions.rs:20-40 Identity::of (path, size, mtime SECONDS, real path) (copy)",
  "crates/forge-tools/src/launch.rs:124-150 identities() (size, mtime with ns) (copy)",
  "crates/forge-services/src/socket.rs:45-47 identity (dev, inode) (copy)"],
 "DUP DIFFERENCE: four definitions of a file's identity. Input: a tool binary rewritten in place at the same size within the same second (e.g. `uv tool install --force` of a same-size build): versions.rs Identity (whole-second mtime, no inode/ctime) is unchanged, so the cached version/probe/provided answer of the old binary is reused; launch.rs would see the ns change. memory.rs guards racy timestamps (RACY_NS), the others do not.",
 "defect")

c("cross-run kept answers store (tool-versions.json)",
 ["crates/forge-tools/src/versions.rs:59-146 VersionCache (owner)",
  "crates/forge-app/src/environments.rs:353-363 key \"probe|<eco>|{Identity:?}\" (Debug format as a persisted key)",
  "crates/forge-tools/src/provided.rs:61-66 key \"provided|<dir>|<argv>|<identities>\""],
 "NAME+DR9: a store named the 'version cache' in tool-versions.json holds three kinds of answers distinguished by ad-hoc string prefixes, one keyed by a Debug rendering; there is no type per entry kind. facts/git-exe is a fourth kept fact in a separate plain-text file with no identity check (git.rs:73-92).",
 "smell")

c("hook decisions performing state writes",
 ["crates/forge-app/src/hook/decide/events.rs:60-62 session_env calls ports.launch_dirs",
  "crates/forge-app/src/hook/runtime/mod.rs:506-514 launch_dirs writes launcher scripts (write_launchers) inside a port query",
  "crates/forge-app/src/hook/decide/events.rs:148 on_person_prompt -> ports.snapshot()",
  "crates/forge-app/src/hook/runtime/mod.rs:274-278 snapshot writes bases/<id>/ copies inside a port query"],
 "INV7/DR12 ('decision code returns effects; the runtime performs them'): two ports called during decide write files under the cache and the session store, so a decision that is later discarded (panic caught in hook/mod.rs:100, NoOpinion) still leaves launchers and base copies on disk.",
 "drift")

c("whether a file changed since the diff read it",
 ["crates/forge-apply/src/write.rs:136-160 perform_all with current() (owner: lossy UTF-8, NotFound|IsADirectory -> None)",
  "crates/forge-app/src/apply/round.rs:231-233 is_stale: read_to_string().ok() != before (copy)",
  "crates/forge-apply/src/actual.rs:38-55 Actual::text (strict UTF-8 error) (related reader)"],
 "DUP DIFFERENCE: three readers of 'the file's text now'. Input: a proposed setup file that is not UTF-8: is_stale reads Err -> None != Some(before) and calls the proposal stale on every round, while the writer compares the lossy text and finds it unchanged; Actual::text errors on the same file.",
 "drift")

c("unstaged edits set aside for a commit run",
 ["crates/forge-check/src/writes.rs:11-58 Unstaged (owner)"],
 "DR9+DOC defect: the patch is written to `git rev-parse --git-dir`/forge-unstaged.patch and its mere existence refuses later runs, but the message tells the person to run `git apply .git/forge-unstaged.patch`. Input: a linked git worktree (git-dir is <main>/.git/worktrees/<name>, `.git` is a file): the printed path does not exist.",
 "defect")

c("temporary files written into the working tree",
 ["crates/forge-app/src/audit.rs:234-249 forge_audit_<pid>_<n><ext> in the unit directory",
  "crates/forge-app/src/audit.rs:264-336 Written writes examples and config files in cwd, removed on Drop (errors swallowed)",
  "crates/forge-check/src/scratch.rs (owner of run scratch under state)"],
 "DR9/INV6 smell: the audit writes and deletes files in the repository itself rather than the run scratch; a killed process leaves forge_audit_* files in the project (no sweep), and concurrent hooks see them in git status.",
 "smell")

c("git invocation defaults (no optional locks, no maintenance)",
 ["crates/forge-core/src/world/git.rs:97-103 Git::invocation (owner)",
  "crates/forge-app/src/hook/snapshot.rs:186-199 BashTrees::invocation (copy)"],
 "DUP + INV3: the snapshot builds its own git Invocation outside the Git port with the same -c flags and GIT_OPTIONAL_LOCKS; a flag added to the port (to keep git from writing the repository's state) does not reach Bash snapshots. snapshot.rs:236 Duration::from_secs(30) (LIT).",
 "drift")

c("Claude Code worktree directory excluded from snapshots",
 ["crates/forge-app/src/hook/snapshot.rs:20 left_out: \".claude/worktrees/\"",
  "crates/forge-app/src/hook/snapshot.rs:215 \":(exclude).claude/worktrees\""],
 "DUP+INV7+LIT: Claude Code's worktree path is known outside the host module, twice, in two spellings; turn snapshots and Bash snapshots must agree on it.",
 "drift")

c("clock of a lifecycle deadline",
 ["crates/forge-core/src/world/clock.rs Clock port (owner)",
  "crates/forge-check/src/run.rs:226, exec/mod.rs:117, exec/action/once.rs:63 Instant::now",
  "crates/forge-services/src/start.rs:164,179, lock.rs:33, control.rs:62, child.rs:153, socket.rs:86, server.rs:139, types/service/*.rs",
  "crates/forge-app/src/hook/runtime/mod.rs:361, hook/runtime/types.rs:96, hook/snapshot.rs:214, pack/judge.rs:95"],
 "INV3/DR6: run budgets, service start waits, idle limits and hook waits read the monotonic clock directly instead of the World's Clock port, while the supervision lifecycle uses Clock::since_epoch: the lifecycles mix two clocks. pack/judge.rs:100 Duration::from_millis(500) (LIT).",
 "smell")

c("level bases (record places) of a project",
 ["crates/forge-apply/src/place.rs:162 Bases::project (owner)",
  "crates/forge-app/src/project.rs:75,162 (delegate)",
  "crates/forge-app/src/hook/runtime/edits.rs:68 (delegate, rebuilt from scope)",
  "crates/forge-app/src/remove.rs:42 Bases::project(PathBuf::from(\"/\"), claude, record) (copy with a fake root)"],
 "NAME/smell: remove.rs builds other repositories' Bases with root \"/\" to read their machine records, then resolves their recorded paths with b.abs(): any Root::Base path in another machine record resolves under /, so keep_shared compares against wrong absolute paths; only Claude-dir paths are meaningful.",
 "smell")

c("self-update install method",
 ["crates/forge-app/src/self_update.rs:28-32,54-65 method() of <state>/install.toml"],
 "ERR+DR4: an unreadable or malformed install.toml and a missing one are both None, merged with Cargo: a script install whose marker is corrupt is told it was built from source.",
 "smell")

c("state paths computed by the test harness",
 ["crates/forge-tests/src/state.rs:15-90 repo_id, repo_state, machine_record, session_store, rule_state, capability_log_path, facts_dir, selector_dir, types_socket (test)",
  "crates/forge-tests/src/release.rs:65, npm.rs:90, uv.rs:34, paths.rs:186 (test)"],
 "test DUP (deliberate black-box copy of spec 12): the harness re-derives the layout, including types_socket's 103-byte fallback rule; no test covers launch.json, activation.json, memory or the user-level-from-command path where product's two answers differ.",
 "smell")

out={"modality":"state and lifecycles","candidates":C}
json.dump(out,open("/private/tmp/claude-503/s/086674814698/scratchpad/inv/conv/r1-3.json","w"),indent=1)
print(len(C))
