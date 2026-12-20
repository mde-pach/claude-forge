import json
C=[]
def c(concept,impls,what,sev): C.append(dict(concept=concept,implementations=impls,what=what,severity=sev))

c("repository path of an absolute path",
 ["crates/forge-core/src/relpath.rs:7 relative_to owner",
  "crates/forge-app/src/exec.rs:51 copy same_as relpath::relative_to (strip_prefix, lossy, '' outside)",
  "crates/forge-app/src/capability.rs:20 copy (canonicalize both, backslash->slash)",
  "crates/forge-app/src/pipeline.rs:137 copy (backslash->slash)",
  "crates/forge-app/src/hook/cache.rs:353 copy",
  "crates/forge-app/src/hook/cache.rs:384 copy",
  "crates/forge-capabilities/src/digest.rs:92 copy",
  "crates/forge-check/src/base_tree.rs:128 copy",
  "crates/forge-check/src/exec/action.rs:183 copy",
  "crates/forge-ecosystems/src/python/types.rs:397 copy",
  "crates/forge-ecosystems/src/typescript/types.rs:316 copy",
  "crates/forge-ecosystems/src/python/environment.rs:54 copy",
  "crates/forge-guard/src/decider/discard.rs:49 copy",
  "crates/forge-guard/src/permission.rs:161 copy (backslash->slash)",
  "crates/forge-guard/src/context.rs:66 copy (display form)",
  "crates/forge-tools/src/served.rs:35 copy (own normal())",
  "crates/forge-tools/src/served.rs:84 copy",
  "crates/forge-tools/src/served.rs:129 copy",
  "crates/forge-tools/src/unit.rs:39 copy"],
 "DUP DR2: ~18 inline Path::strip_prefix(root)+to_string_lossy re-decide what relpath::relative_to owns. DIFFERENCE: relative_to normalises lexically and returns None for non-UTF-8; the copies do neither, so for /repo/a/../b.py relative_to gives 'b.py' while exec.rs:51/hook/cache.rs give 'a/../b.py'; for a non-UTF-8 name the copies give a U+FFFD-mangled path that names no file. Five copies (capability.rs:22, pipeline.rs:138, permission.rs:160, python/types.rs:353, typescript/types.rs:313, model roles/source.rs:119) also replace '\\\\' with '/', which on Unix rewrites a real file 'a\\\\b.py' into 'a/b.py' (another path).",
 "defect")

c("path relative to a unit of a repository path",
 ["crates/forge-check/src/exec/mod.rs:184 UnitData::relative (no owner in forge-model Unit)",
  "crates/forge-check/src/exec/files.rs:59 copy rel_of (None outside)",
  "crates/forge-check/src/exec/action/once.rs:39 copy (sub dir)",
  "crates/forge-check/src/run/jobs.rs:275 copy",
  "crates/forge-check/src/run/steps.rs:203 copy (strip_prefix(top) without '/')",
  "crates/forge-model/src/units.rs:171 copy (&f[dir.len()+1..])",
  "crates/forge-model/src/units.rs:190 copy",
  "crates/forge-sdk/src/action.rs:171 copy (Change::in_unit)",
  "crates/forge-app/src/hook/runtime/mod.rs:307 copy (strip_prefix(unit.dir()) without '/')"],
 "DUP: Unit has path_of (unit-relative -> repository) but not the inverse, so 9 places strip '<dir>/' themselves with different outside-answers: files.rs:59 gives None, exec/mod.rs:184/jobs.rs:275/once.rs:39/sdk give the path unchanged, steps.rs:203 and runtime/mod.rs:307 strip without the '/' boundary (dir 'pkg' vs path 'pkg2/x' gives '2/x'; safe today only because callers pre-select the unit).",
 "drift")

c("whether a repository path is at or below a directory",
 ["crates/forge-model/src/units.rs:122 Units::of_path inline",
  "crates/forge-apply/src/place.rs:74 ArtifactPath::is_under ('' covers nothing)",
  "crates/forge-app/src/hook/cache.rs:50 copy ('' covers all)",
  "crates/forge-apply/src/setup/propose.rs:324 copy",
  "crates/forge-check/src/exec/mod.rs:293 copy",
  "crates/forge-check/src/exec/keys/tree.rs:98 copy",
  "crates/forge-check/src/run/steps.rs:153 copy (strictly below)",
  "crates/forge-extensions/src/python/condor.rs:212 copy",
  "crates/forge-extensions/src/python/whole.rs:99 copy",
  "crates/forge-extensions/src/support/mod.rs:191 copy",
  "crates/forge-model/src/units.rs:192 copy",
  "crates/forge-model/src/roles/parts.rs:109 copy",
  "crates/forge-tools/src/served.rs:153 copy",
  "crates/forge-tools/src/launch.rs:175 copy",
  "crates/forge-guard/src/decider/discard.rs:57 copy covers",
  "crates/forge-guard/src/decider/package.rs:135 Path::starts_with variant"],
 "DUP: no relpath owner for 'dir covers path'; 16 inline 'd.is_empty() || p == d || p.starts_with(d+\"/\")' variants. DIFFERENCE for dir '': ArtifactPath::is_under(Base, \"\") is false for every path while cache.rs:50/served.rs:153/discard.rs:57 treat '' as the whole repository; condor.rs:212 and support/mod.rs:191 treat '' as covering nothing ('' + '/' prefix).",
 "drift")

c("directory of a repository path",
 ["crates/forge-core/src/relpath.rs:69 dir_of owner",
  "crates/forge-check/src/catalogue.rs:67 copy, pub fn dir_of (no trailing-'/' trim)",
  "crates/forge-model/src/files.rs:231 copy dirname",
  "crates/forge-apply/src/desired/tools.rs:109 copy",
  "crates/forge-apply/src/setup/propose.rs:117 copy",
  "crates/forge-check/src/exec/action/tool.rs:111 copy",
  "crates/forge-check/src/exec/keys/tree.rs:152 copy",
  "crates/forge-tools/src/config/mod.rs:45 copy parent()",
  "crates/forge-guard/src/decider/discard.rs:45 copy",
  "crates/forge-model/src/units.rs:224 copy"],
 "DUP: relpath::dir_of exists; forge-check even exports a second pub dir_of. DIFFERENCE: for 'a/b/' relpath::dir_of gives 'a', catalogue::dir_of and model files::dirname give 'a/b'.",
 "drift")

c("each directory at and above a repository directory",
 ["crates/forge-core/src/relpath.rs:74 ancestors owner",
  "crates/forge-app/src/servers.rs:335 copy up() (strings)",
  "crates/forge-app/src/environments.rs:272 copy up() (Paths, take_while starts_with root)",
  "crates/forge-check/src/exec/keys/tree.rs:143 copy (loop popping dir)",
  "crates/forge-tools/src/config/mod.rs:45 copy parent() loop"],
 "DUP: relpath::ancestors is the owner of 'the nearest X at or above'; four hand-rolled walks re-decide it.",
 "smell")

c("joined repository path of a directory and a name",
 ["crates/forge-core/src/relpath.rs:84 join owner (drops '' and '.' segments)",
  "crates/forge-model/src/files.rs:220 copy join (keeps '.' and '//')",
  "crates/forge-tools/src/config/mod.rs:37 copy join",
  "crates/forge-apply/src/setup/mod.rs:103 copy join",
  "crates/forge-check/src/exec/mod.rs:188 copy UnitData::repo_path",
  "crates/forge-model/src/units.rs:84 Unit::path_of delegate (to model files::join, not relpath)"],
 "DUP: four private joins beside relpath::join. DIFFERENCE: relpath::join(\"pkg\", \"./a\") is 'pkg/a', model files::join and apply setup join give 'pkg/./a'; join('', '') differs too.",
 "drift")

c("file name of a repository path",
 ["crates/forge-apply/src/place.rs:80 ArtifactPath::name",
  "crates/forge-check/src/exec/action/tool.rs:189 copy",
  "crates/forge-check/src/exec/keys/tree.rs:103 copy",
  "crates/forge-check/src/exec/files/sets.rs:18 copy",
  "crates/forge-check/src/functions/tests.rs:137 copy",
  "crates/forge-check/src/functions/locks.rs:183 copy",
  "crates/forge-model/src/plan/scope.rs:140 copy",
  "crates/forge-model/src/deps.rs:284 copy",
  "crates/forge-packs/src/load/checks.rs:212 copy",
  "crates/forge-packs/src/model/data.rs:261 copy",
  "crates/forge-packs/src/model/files.rs:92 copy",
  "crates/forge-extensions/src/supply_chain/new_deps/mod.rs:172 copy"],
 "DUP: relpath has dir_of but no name_of; 12 inline rsplit('/') copies.",
 "smell")

c("last segment, parent and ancestors of a path-shaped id",
 ["crates/forge-core/src/ids.rs:202 last/parent/ancestors owner (PackId, item ids)",
  "crates/forge-app/src/apply/tour.rs:40 copy with_parents (ancestors on String)",
  "crates/forge-app/src/apply/tour.rs:85 copy parent",
  "crates/forge-app/src/apply/tour.rs:158 copy last",
  "crates/forge-app/src/report/text.rs:176 copy last",
  "crates/forge-app/src/hook/decide/norms.rs:10 copy shown",
  "crates/forge-cli/src/tour.rs:473 copy last",
  "crates/forge-cli/src/tour.rs:494 copy last"],
 "DUP DR1: ids are stringified into report/tour models and their segments re-derived with rsplit('/') instead of the typed id's last()/parent()/ancestors().",
 "smell")

c("whether an id is within a pack",
 ["crates/forge-core/src/ids.rs:253 PackId::is_within owner",
  "crates/forge-packs/src/load/checks.rs:364 copy on strings",
  "crates/forge-app/src/pack/test.rs:42 copy named()",
  "crates/forge-app/src/report/mod.rs:387 copy"],
 "DUP: PackId::is_within decides containment; three string prefix copies re-decide it.",
 "drift")

c("lexically normalised path",
 ["crates/forge-core/src/relpath.rs:51 normalize_lexically owner",
  "crates/forge-tools/src/served.rs:137 copy normal()"],
 "DUP. DIFFERENCE: for relative '../x' normalize_lexically keeps '../x', served.rs normal() gives 'x' (pop on empty).",
 "drift")

c("repository path of a path a tool printed",
 ["crates/forge-check/src/exec/action.rs:179 repo_path (strip_prefix exec.root/exec.repo, trim './', join unit)",
  "crates/forge-tools/src/read/mod.rs:240 copy Reading::repo_path (text replace of prefixes, canonical prefixes, strips './' repeatedly)",
  "crates/forge-check/src/exec/shell.rs:134 copy (unit.repo_path(trim './'))",
  "crates/forge-check/src/exec/shell.rs:146 copy"],
 "DUP: two crates decide how tool output paths become repository paths. DIFFERENCE: tools replaces the prefix anywhere in the string (replace, not strip) and also matches the canonical root; check only strips the literal root, so a tool printing /private/var/... for a /var/... root is unit-joined by check and repo-relative by tools.",
 "drift")

c("default timeout of a run check's action",
 ["crates/forge-packs/src/load/items/enforce.rs:249 DEFAULT_TIMEOUT_SECS = 300",
  "crates/forge-check/src/policy.rs:249 ACTION_TIMEOUT = 300 (RunPolicy.default_timeout)"],
 "DUP LIT DR13: the same number is decided at load (enforce.rs fills every RunCheck.timeout) and in the run policy; nothing ties them.",
 "drift")

c("timeout of an install",
 ["crates/forge-tools/src/provision.rs:85 INSTALL_TIMEOUT 15 min",
  "crates/forge-app/src/pack/install.rs:21 INSTALL_TIMEOUT 600 s"],
 "DUP LIT: two consts named the same with different values (900 s vs 600 s) outside any policy table.",
 "drift")

c("time limit for asking a manager or a server",
 ["crates/forge-services/src/policy.rs:57 WAITS.question 20 s owner",
  "crates/forge-app/src/environments.rs:29 ASK_LIMIT 20 s",
  "crates/forge-tools/src/served.rs:19 ASK_LIMIT 60 s",
  "crates/forge-tools/src/provided.rs:17 LIMIT 60 s",
  "crates/forge-tools/src/resolve.rs:224 VERSION_TIMEOUT 30 s",
  "crates/forge-ecosystems/src/python/probe.rs:28 LIMIT 10 s",
  "crates/forge-ecosystems/src/docker/socket.rs:17 PING_TIMEOUT 400 ms",
  "crates/forge-app/src/hook/runtime/types.rs:30 HOOK_WAITS ping 300 ms question 2 s inline",
  "crates/forge-app/src/hook/runtime/mod.rs:58 PS_TIMEOUT 2 s",
  "crates/forge-app/src/hook/snapshot.rs:236 bare 30 s",
  "crates/forge-app/src/pack/judge.rs:31 TYPES_LOADED_WAIT 180 s"],
 "LIT DR13: durations scattered as module consts or bare literals instead of RunPolicy/Budgets/Supervision/Waits; snapshot.rs:236 and runtime/types.rs:30 are bare literals in logic.",
 "smell")

c("pause between two polls",
 ["crates/forge-services/src/policy.rs:60 WAITS.poll 20 ms owner",
  "crates/forge-app/src/hook/runtime/mod.rs:52 COLLECT_POLL 50 ms",
  "crates/forge-core/src/world/interrupt.rs:21 POLL 50 ms",
  "crates/forge-app/src/pack/judge.rs:100 bare 500 ms",
  "crates/forge-services/src/types/service/connections.rs:259 bare 200 ms",
  "crates/forge-core/src/world/proc.rs:309 bare 10*tries ms",
  "crates/forge-core/src/world/proc.rs:520 bare 200 us..10 ms"],
 "DUP LIT: Waits.poll is 'the pause between two polls'; five other poll pauses with other values, two bare in logic.",
 "smell")

c("json state file read and written",
 ["crates/forge-app/src/hook/store.rs:139 write_json / :145 read_json owner (pub(crate), reached from exec.rs and activate.rs outside hook)",
  "crates/forge-tools/src/versions.rs:77 copy load (corrupt -> default)",
  "crates/forge-tools/src/versions.rs:137 copy save (create_dir_all redundant with write_atomic)",
  "crates/forge-tools/src/provision.rs:413 copy failures (corrupt -> default)",
  "crates/forge-tools/src/provision.rs:435 copy",
  "crates/forge-services/src/start.rs:60 copy read (corrupt -> None)",
  "crates/forge-services/src/start.rs:68 copy write (redundant create_dir_all)"],
 "DUP ERR: four state stores each re-implement read-JSON/atomic-write. DIFFERENCE: read_json fails on corrupt JSON; versions/provision/start silently treat it as empty.",
 "drift")

c("reader of the session plan cache",
 ["crates/forge-app/src/hook/cache.rs:419 PlanCache owner",
  "crates/forge-app/src/exec.rs:66 copy plan_key (reads project.json as Value, plucks \"key\", file name literal)"],
 "DR9 DUP: second reader of the plan cache format; the file name 'project.json' is composed outside Home and the PlanCache.",
 "drift")

c("state file paths under a repository's state",
 ["crates/forge-core/src/world/home.rs:228 Home owner",
  "crates/forge-app/src/exec.rs:44 launch.json",
  "crates/forge-app/src/activate.rs:109 activation.json",
  "crates/forge-tools/src/provision.rs:408 tools/failures.json",
  "crates/forge-check/src/scratch.rs:16 runs/<id>",
  "crates/forge-check/src/run.rs:205 rules/",
  "crates/forge-app/src/remove.rs:40 record.toml (copy of Home::machine_record)",
  "crates/forge-app/src/pack/files.rs:67 knows forge_services TYPES_STEM in repo state"],
 "DUP: ARCHITECTURE gives forge-core the state paths; seven files compose them with literals. remove.rs:40 re-derives Home::machine_record and gives meaning to record.is_file() (DR9).",
 "drift")

c("private directory of the user",
 ["crates/forge-app/src/hook/store.rs:133 private_dir",
  "crates/forge-capabilities/src/store.rs:119 copy (create_dir_all + set_permissions DIR_MODE)"],
 "DUP: two crates make a user-only directory; no core owner beside write_atomic_mode.",
 "smell")

c("line appended to a log file",
 ["crates/forge-app/src/hook/runtime/effects.rs:25 append",
  "crates/forge-capabilities/src/log.rs:88 copy (mode FILE_MODE)",
  "crates/forge-services/src/server.rs:125 copy append()",
  "crates/forge-core/src/world/debug.rs:16 copy"],
 "DUP: four OpenOptions create+append openers with differing permissions (only capabilities sets a mode).",
 "smell")

c("lock file of a guarded write",
 ["crates/forge-core/src/release.rs:41 lock_file owner",
  "crates/forge-services/src/lock.rs:21 copy (create_dir_all + OpenOptions no truncate)",
  "crates/forge-tools/src/provision.rs:420 copy (File::create truncates)"],
 "DUP: release::lock_file opens a lock with its directory; two copies; provision's truncates the lock file.",
 "smell")

c("executable file written",
 ["crates/forge-core/src/fs.rs:34 write_atomic_mode(Mode::Set(0o755)) owner",
  "crates/forge-apply/src/write.rs:84 delegate",
  "crates/forge-app/src/exec.rs:104 delegate",
  "crates/forge-app/src/pack/policy.rs:116 copy (write then set_permissions)",
  "crates/forge-check/src/exec/shell.rs:245 copy (fs::write then set_permissions, #[cfg(unix)])",
  "crates/forge-tools/src/provision.rs:592 copy (non-atomic)",
  "crates/forge-core/src/archive.rs:76 copy"],
 "DUP LIT: the 0o755 bits and write-then-chmod are repeated; three copies are not atomic (a reader can run a half-written launcher).",
 "smell")

c("launcher script running a command line",
 ["crates/forge-app/src/exec.rs:91 write_launchers",
  "crates/forge-check/src/exec/shell.rs:242 copy launcher()",
  "crates/forge-tools/src/provision.rs:590 copy"],
 "DUP: three '#!/bin/sh\\nexec ... \"$@\"' generators with three quoting choices (own quoted(), shell::join, shell::quote per word).",
 "drift")

c("shell quoting of a word",
 ["crates/forge-core/src/shell.rs:4 quote owner",
  "crates/forge-app/src/servers.rs:441 copy shell_word (safe set lacks '%')",
  "crates/forge-app/src/exec.rs:93 copy quoted (always quotes)",
  "crates/forge-app/src/activate.rs:171 copy quoted (always quotes)"],
 "DUP. DIFFERENCE: for 'a%b' shell::quote gives a%b, servers::shell_word gives 'a%b'.",
 "drift")

c("command line shown from a unit's directory",
 ["crates/forge-check/src/exec/action.rs:215 command_line"],
 "DEFECT: format!(\"(cd {unit} && {line})\") does not quote the unit directory while the line is shell-quoted; unit 'my pkg' gives '(cd my pkg && ruff ...)', a command the person cannot paste (exec/shell.rs:39, once.rs:69).",
 "defect")

c("whether a file is executable",
 ["crates/forge-core/src/fs.rs:58 is_executable owner",
  "crates/forge-app/src/exec.rs:123 copy (identical)",
  "crates/forge-guard/src/context.rs:30 copy (default method, std::fs in a pure crate)"],
 "DUP; guard's copy also puts file-system access in forge-guard, which ARCHITECTURE declares pure.",
 "drift")

c("first executable of a name on a search path",
 ["crates/forge-core/src/world/env.rs:128 Env::find_executable owner",
  "crates/forge-tools/src/runner.rs:36 copy SearchPath::find",
  "crates/forge-app/src/exec.rs:110 copy on_path (minus launch root)"],
 "DUP: the PATH lookup is re-decided twice.",
 "smell")

c("text of a file with neutralised replacements",
 ["crates/forge-core/src/fs.rs:65 copy_replacing owner (bytes)",
  "crates/forge-tools/src/ops.rs:153 copy Copies::text (str)"],
 "DUP. DIFFERENCE: for a non-UTF-8 file copy_replacing writes the copy, Copies::text returns None, so the server is shown no text while the command line reads the copy.",
 "drift")

c("files a reader writes for a run",
 ["crates/forge-check/src/exec/action/tool.rs:222 write_files",
  "crates/forge-tools/src/sdk.rs:168 copy write_files"],
 "DUP: both render WrittenFrom::{Text,Empty,Data,Blocks} into files and placeholders. DIFFERENCE: Blocks are written by check, refused by tools sdk.",
 "drift")

c("data entry named by '<data>.<key>'",
 ["crates/forge-check/src/exec/action.rs:204 data_entry",
  "crates/forge-tools/src/sdk.rs:198 copy data_entry",
  "crates/forge-check/src/exec/action.rs:210 data_list",
  "crates/forge-tools/src/sdk.rs:205 copy kept_codes"],
 "DUP DR1: the reference is split on '.' at every use in two crates instead of parsed once at load into a typed ref.",
 "drift")

c("files an action changed and their restoration",
 ["crates/forge-check/src/exec/action.rs:219 snapshot/changed/restore",
  "crates/forge-check/src/exec/action/fix.rs:21 copy (inline changed)",
  "crates/forge-apply/src/setup/mod.rs:136 copy (snapshot/put_back with read_to_string)"],
 "DUP. DIFFERENCE: check compares bytes; apply reads text strictly, so a non-UTF-8 file reads as None (absent): if a failing setup command rewrites such a file as UTF-8, put_back writes 'was None' and deletes it.",
 "defect")

c("identity of a file telling a kept answer still holds",
 ["crates/forge-model/src/ports.rs:55 WorkTree::identity (ns, inode, ctime)",
  "crates/forge-tools/src/launch.rs:126 copy identities (size, mtime ns)",
  "crates/forge-tools/src/versions.rs:26 copy Identity::of (size, mtime seconds)",
  "crates/forge-app/src/environments.rs:299 copy (size, mtime seconds)",
  "crates/forge-ecosystems/src/python/reach.rs:15 copy stamp (len, modified)",
  "crates/forge-model/src/ports.rs:103 copy ns-since-epoch closure (also :57)"],
 "DUP: five file-identity definitions. DIFFERENCE: versions.rs and environments.rs use whole-second mtime, so a binary or input replaced by one of the same size within the same second keeps the stale kept version/answer; launch.rs uses nanoseconds.",
 "defect")

c("kept answer of a command while its inputs are unchanged",
 ["crates/forge-tools/src/provided.rs:59 key provided|dir|argv|identities",
  "crates/forge-app/src/environments.rs:278 copy key ask|dir|argv|inputs",
  "crates/forge-tools/src/resolve.rs:601 copy per-run key argv|args",
  "crates/forge-tools/src/versions.rs:85 key identity|args"],
 "DUP: the cache key of an asked command is composed four ways with argv.join(\" \"); ['a b'] and ['a','b'] give the same key. NAME: VersionCache.Entry.version holds any kept answer.",
 "drift")

c("file-system access in a pure model crate",
 ["crates/forge-model/src/ports.rs:51 WorkTree std::fs",
  "crates/forge-model/src/ports.rs:100 MemoryFile std::fs",
  "crates/forge-model/src/ports.rs:109 MemoryFile::keep copy of write_atomic (pid-named aside, then rename)"],
 "INV3 boundary: ARCHITECTURE says forge-model is pure (facts in, plan out), yet the real file implementations live there; keep() re-implements core fs::write_atomic.",
 "drift")

c("unique scratch name in this process",
 ["crates/forge-app/src/check.rs:97 pid holder",
  "crates/forge-app/src/audit.rs:160 pid+index",
  "crates/forge-app/src/audit.rs:234 pid+counter",
  "crates/forge-app/src/pack/test.rs:56 pid dir",
  "crates/forge-app/src/hook/runtime/types.rs:205 pid dir",
  "crates/forge-check/src/run.rs:169 pid+nanos",
  "crates/forge-model/src/ports.rs:111 pid aside",
  "crates/forge-services/src/socket.rs:38 pid link"],
 "DUP: eight ad-hoc std::process::id() naming schemes where tempfile is already a dependency; pid-only names collide across threads.",
 "smell")

c("atomic replacement of a symbolic link",
 ["crates/forge-tools/src/provision/path.rs:44 tempfile make_in + persist",
  "crates/forge-services/src/socket.rs:30 copy (pid tmp + rename)"],
 "DUP: two implementations of 'make a link, replacing what is there'.",
 "smell")

c("layout left by an earlier version",
 ["crates/forge-tools/src/provision/path.rs:34"],
 "COMPAT: 'Anything else at the directory's path (a link or a file an earlier layout left) gives way to it' handles an old on-disk layout; forbidden.",
 "smell")

c("scratch file written by pack code",
 ["crates/forge-extensions/src/terraform/tflint.rs:90",
  "crates/forge-extensions/src/terraform/tflint.rs:97",
  "crates/forge-extensions/src/terraform/tflint.rs:156",
  "crates/forge-extensions/src/python/condor.rs:220",
  "crates/forge-extensions/src/python/whole.rs:116",
  "crates/forge-extensions/src/python/alembic/squawk.rs:60",
  "crates/forge-extensions/src/openapi/specs.rs:148",
  "crates/forge-extensions/src/kubernetes/helm/lint.rs:78"],
 "DUP INV5: no forge-sdk owner for writing a file in the call's scratch; eight create_dir_all+fs::write copies in pack code, each mapping to ExtError::Write by hand.",
 "smell")

c("dependency sections of a package.json",
 ["crates/forge-ecosystems/src/typescript/mod.rs:202 list",
  "crates/forge-extensions/src/supply_chain/new_deps/npm.rs:13 copy NPM_SECTIONS",
  "crates/forge-extensions/src/typescript/public_api.rs:27 own package.json parse"],
 "DUP LIT: the four section names and package.json parsing are repeated in pack code instead of read through the ecosystem's manifest reader.",
 "drift")

c("short hex digest of a path",
 ["crates/forge-core/src/world/home.rs:33 RepoId::of_physical_path",
  "crates/forge-services/src/socket.rs:26 copy address() (sha256 of encoded bytes, 8 bytes hex)",
  "crates/forge-services/src/server.rs:104 Fingerprint::of (sha256 hex not via Sha256Hex)",
  "crates/forge-tests/src/state.rs:16 test copy repo_id (hashes display(), lossy)"],
 "DUP: the 16-hex path digest is computed twice in product; the test copy differs for non-UTF-8 paths (display() vs encoded bytes).",
 "smell")

c("lone placeholder of a template word",
 ["crates/forge-services/src/types/config.rs:230 lone_placeholder",
  "crates/forge-tools/src/served.rs:250 copy",
  "crates/forge-packs/src/load/items/policy.rs:135 copy (no inner-brace filter)",
  "crates/forge-core/src/template.rs:16 parts (owner of placeholder syntax, no lone fn)"],
 "DUP DR1: '{name}' alone is recognised three times beside core::template. DIFFERENCE: '{a}{b}' is no lone placeholder for services/tools, but policy.rs gives name 'a}{b'.",
 "drift")

c("value words of a flagged placeholder",
 ["crates/forge-tools/src/ops.rs:319 value_words ({name} or {name:flag})",
  "crates/forge-tools/src/launch.rs:114 copy flagged ({name:flag} only)"],
 "DUP: both parse '{name:flag}', check 'environment.' prefix or provided. DIFFERENCE: with no values ops gives [] while launch gives None (word kept as written).",
 "drift")

c("table of a tool config read in its file's dialect",
 ["crates/forge-tools/src/config/mod.rs:53 holds_part via DialectKind::of_file owner",
  "crates/forge-sdk/src/action.rs:259 copy ConfigPlace::read (.toml else strict JSON, table split on '.')",
  "crates/forge-extensions/src/typescript/test_runners/edit.rs:57 copy (by extension)",
  "crates/forge-apply/src/diff/mod.rs:107 copy (json/jsonc by extension)"],
 "DUP. DIFFERENCE: for a YAML or JSONC config place, tools reads it in its dialect while sdk ConfigPlace::read parses it as strict JSON and returns None; a table key containing '.' is split by sdk.",
 "defect")

c("segments of a json pointer",
 ["crates/forge-apply/src/setup/edit.rs:38 pointer_path",
  "crates/forge-packs/src/model/support.rs:544 copy",
  "crates/forge-tools/src/config/mod.rs:306 copy",
  "crates/forge-packs/src/issues.rs:173 encode",
  "crates/forge-tools/src/config/mod.rs:353 copy encode"],
 "DUP DR1: RFC 6901 escaping decoded three times and encoded twice, at use time.",
 "smell")

c("toml table walked for an edit",
 ["crates/forge-core/src/toml_doc.rs:8 table_mut owner",
  "crates/forge-ecosystems/src/python/mod.rs:208 copy (manual entry/or_insert, non-implicit)"],
 "DUP. DIFFERENCE: the copy creates an explicit [project] table where table_mut makes it implicit.",
 "smell")

c("version of an installed package from its manifest",
 ["crates/forge-app/src/wiring.rs:118 manifest_version (Version::parse)",
  "crates/forge-app/src/servers.rs:371 copy installed (Version::coerce)"],
 "DUP. DIFFERENCE: a manifest version '1.2' gives Some(1.2.0) in servers.rs and None in wiring.rs (06.15 manifest version unknown).",
 "defect")

c("site-packages and interpreter of a python environment",
 ["crates/forge-ecosystems/src/python/environment.rs:71 site_files (lib, lib64)",
  "crates/forge-ecosystems/src/python/reach.rs:265 copy site_packages (lib, Lib)",
  "crates/forge-ecosystems/src/python/probe.rs:57 interpreter (bin/python3, bin/python, Scripts/python.exe)",
  "crates/forge-ecosystems/src/python/environment.rs:118 copy (bin/python only)"],
 "DUP. DIFFERENCE: a venv with only lib64/python3.x/site-packages is read by environment.rs, missed by reach.rs; a venv with only bin/python3 is probed but environment.rs skips its isolation check (python.exists() false -> Ok).",
 "defect")

c("file name form of a path-shaped id",
 ["crates/forge-apply/src/desired/norms.rs:21 stem (forge-<pack, / as ->)",
  "crates/forge-app/src/pack/policy.rs:180 copy",
  "crates/forge-app/src/pack/catalogue.rs:43 copy",
  "crates/forge-check/src/exec/shell.rs:233 copy (unit dir)",
  "crates/forge-check/src/exec/action/tool.rs:96 copy",
  "crates/forge-check/src/exec/action/code.rs:142 copy",
  "crates/forge-extensions/src/kubernetes/helm/lint.rs:79 copy ('/' as '_')"],
 "DUP DEFECT: replace('/', \"-\") is not injective because id segments allow '-': packs 'a/b-c' and 'a-b/c' both get norms file forge-a-b-c.md, and rules 'x/y-z' and 'x-y/z' share a scratch call dir.",
 "defect")

c("text of a file read lossily",
 ["crates/forge-check/src/change.rs:147 text",
  "crates/forge-check/src/functions/mod.rs:129 copy read",
  "crates/forge-ecosystems/src/lsp.rs:254 copy read_text",
  "crates/forge-app/src/hook/runtime/mod.rs:343 copy",
  "crates/forge-apply/src/write.rs:71 copy current",
  "crates/forge-app/src/hook/runtime/mod.rs:301 strict read_to_string (differs)"],
 "DUP. DIFFERENCE: some readers decode lossily, others (runtime/mod.rs:301 manifest_adds, apply actual.rs:46) strictly, so a non-UTF-8 manifest reads as text in one and as absent/error in the other.",
 "drift")

c("content of an optional file",
 ["crates/forge-app/src/project.rs:253",
  "crates/forge-apply/src/write.rs:71 (NotFound|IsADirectory)",
  "crates/forge-apply/src/actual.rs:46 (NotFound|IsADirectory)",
  "crates/forge-apply/src/record.rs:371",
  "crates/forge-capabilities/src/store.rs:128 read_optional",
  "crates/forge-capabilities/src/log.rs:98",
  "crates/forge-sdk/src/files.rs:55 read_text",
  "crates/forge-app/src/hook/store.rs:146"],
 "DUP: eight 'NotFound -> None' readers with no core owner; apply also counts a directory as absent, the others error.",
 "smell")

c("recursive walk of a directory",
 ["crates/forge-packs/src/source.rs:203 read_dir",
  "crates/forge-app/src/pack/files.rs:26 prune",
  "crates/forge-app/src/hook/cache.rs:345 add_tree",
  "crates/forge-check/src/base_tree.rs:74 copy_rec",
  "crates/forge-check/src/base_tree.rs:99 size",
  "crates/forge-tests/src/files.rs:51 walk (test)"],
 "DUP: five recursive read_dir walks with their own sorting/symlink rules (source.rs sorts and follows file links; add_tree sorts and follows dir links via is_dir; copy_rec keeps links).",
 "smell")

c("entries of a directory matching a one-segment glob",
 ["crates/forge-tools/src/serve.rs:67 first_match",
  "crates/forge-tools/src/launch.rs:139 identities glob",
  "crates/forge-app/src/environments.rs:369 holds_entry",
  "crates/forge-app/src/environments.rs:225 copy"],
 "DUP: read_dir + Glob::new + is_match repeated with different dialects (Hidden::Matched vs Dialect::FILES).",
 "smell")

c("path shown to the person",
 ["crates/forge-guard/src/context.rs:64 shown ('the repository root' for root)",
  "crates/forge-capabilities/src/digest.rs:89 Places::show ('.' for root, '~/' for home)",
  "crates/forge-tools/src/unit.rs:37 EnvironmentRecord::place ('' for root)",
  "crates/forge-apply/src/desired/mod.rs:244 ('~/' for home)"],
 "DUP: four renderings of a path for a person with different answers for the root and home.",
 "smell")

c("base copy path of a repository path",
 ["crates/forge-sdk/src/action.rs:154 Change::base_copy (reader)",
  "crates/forge-check/src/change.rs:109 copy (writer, inline join trim '/')",
  "crates/forge-app/src/hook/turn.rs:63 copy_of (turn bases/<id>/files/<path>)"],
 "DUP: the writer of base copies and the reader compute the copy's path separately; nothing ties them.",
 "drift")

c("home-expanded path of a written word",
 ["crates/forge-core/src/relpath.rs:33 resolve owner (~, $HOME)",
  "crates/forge-app/src/environments.rs:331 copy machine_path ('~/' only, {config_dir} with cfg!(target_os))",
  "crates/forge-ecosystems/src/docker/socket.rs:41 HOME via ports.var + '.docker'"],
 "DUP: home expansion and the per-user config directory decided in app with a cfg! platform branch instead of core Env/Home/Platform.",
 "smell")

c("installed binary replaced in place",
 ["crates/forge-core/src/fs.rs:34 write_atomic owner",
  "crates/forge-app/src/self_update.rs:85 copy (fs::copy to fixed '<exe>.update' then rename)"],
 "DUP: a fixed temp name, not removed when rename fails, and not unique across concurrent updates.",
 "smell")

c("toml text read",
 ["crates/forge-core/src/toml_doc.rs:39 parse owner",
  "crates/forge-app/src/self_update.rs:30 copy toml::from_str (install.toml)"],
 "DUP: TOML read outside its owner; a failure becomes None.",
 "smell")

c("pinned forge version of the shared record",
 ["crates/forge-apply/src/record.rs:371 record reader (owner of forge.lock)",
  "crates/forge-launcher/src/pin.rs:89 copy read_pin (hand TOML line parser)"],
 "DR9: a second reader of forge.lock, justified in its doc comment; it accepts only the first key and its own quoting rules, so the two readers can disagree on what the file says.",
 "drift")

c("Claude Code input and settings outside the host module",
 ["crates/forge-app/src/hook/statusline.rs:17 statusline JSON (workspace.current_dir, session_id)",
  "crates/forge-app/src/pipeline.rs:145 user settings.json enabledPlugins",
  "crates/forge-app/src/hook/runtime/mod.rs:162 transcript file read (parse delegated to host)"],
 "INV7: Claude Code's JSON is known only in forge-app's host module; statusline and pipeline read its formats directly. statusline also turns unparsable input into {} (ERR).",
 "drift")

c("json text that does not parse turned into a default",
 ["crates/forge-app/src/host/wire.rs:209 stdin -> {}",
  "crates/forge-app/src/hook/statusline.rs:17 -> Null",
  "crates/forge-services/src/rpc.rs:51 frame -> Null",
  "crates/forge-services/src/rpc.rs:122 body -> Null",
  "crates/forge-apply/src/record.rs:59 RecValue::value -> Null (unreachable: validated at :262)"],
 "ERR: parse failures become a default value instead of a typed error.",
 "smell")

c("record read error classified by message text",
 ["crates/forge-apply/src/record.rs:380"],
 "DR7: matches toml's message.starts_with(\"unknown field\") to choose Refused vs Unreadable; a toml release rewording it changes the error kind.",
 "drift")

c("operation and role references parsed at run time",
 ["crates/forge-check/src/exec/shell.rs:209 {op:<tool>/<op>} split_once('/') with Skip::DoesNotCompile at run",
  "crates/forge-check/src/run/unit_data.rs:131 {role:...} scanned in script text"],
 "DR1: placeholder references in shell text are parsed and validated per run instead of once at load.",
 "smell")

c("scratch files written into the project's working tree",
 ["crates/forge-app/src/audit.rs:240 forge_audit_<pid>_<n>.<ext> in the unit dir",
  "crates/forge-app/src/audit.rs:316 Written::write"],
 "Audit writes and removes files in the repository outside the one writer; a crash leaves forge_audit_* files in the project.",
 "smell")

c("temporary directory removed on drop",
 ["crates/forge-check/src/scratch.rs:27 Scratch",
  "crates/forge-app/src/hook/runtime/types.rs:145 Copies",
  "crates/forge-app/src/audit.rs:326 Written"],
 "DUP: three hand-written Drop cleanups where tempfile::TempDir exists.",
 "smell")

c("existence of a marker file as install completion",
 ["crates/forge-tools/src/provision.rs:401 dir.join(MARKER).is_file()",
  "crates/forge-app/src/pack/install.rs:24 INSTALLED_MARKER"],
 "DR9: a file's existence carries meaning (install complete).",
 "smell")

open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/conv/r2-2.json','w').write(json.dumps({"modality":"standard-library shapes","candidates":C},indent=1))
print(len(C))
