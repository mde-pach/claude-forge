C,R,U="confirmed","refuted","unsure"
V=[]
def v(claim,verdict,evidence,why): V.append(dict(claim=claim,verdict=verdict,evidence=evidence,why=why))
# ---------- multi concepts
v("M0 repository path of an absolute path: all 12 implementations answer the same question (abs path -> repo-relative)",C,
 "crates/forge-core/src/relpath.rs:7 `rest.strip_prefix(normalize_lexically(root))`; crates/forge-check/src/exec/action.rs:179 `p.strip_prefix(root)`; crates/forge-app/src/exec.rs:51 `cwd.strip_prefix(&root)...unwrap_or_default()`; crates/forge-app/src/capability.rs:15 canonicalize both; crates/forge-app/src/activate.rs:56 `env.strip_prefix(root).unwrap_or(env)`; crates/forge-app/src/pipeline.rs:137 `path.strip_prefix(root)`",
 "Each takes an absolute path and a root and returns the path under the root; they are copies whatever their contracts say.")
v("M0 D1 /repo/a/../b.py: relative_to -> b.py; action::repo_path and exec.rs -> a/../b.py",C,
 "relpath.rs:8 `normalize_lexically(path)` vs action.rs:182 `p.strip_prefix(root)` (no normalisation) and exec.rs:51",
 "Path::strip_prefix keeps the `..` component.")
v("M0 D2 root /tmp/r vs printed /private/tmp/r/a.py: ReadContext -> a.py; action::repo_path keeps the absolute path",C,
 "crates/forge-tools/src/read/mod.rs:207 `let canonical = std::fs::canonicalize(p)` adds the physical prefix; action.rs:181 `for root in [exec.root, exec.repo]` as given",
 "Holds whenever exec.root is not physical; roots from git toplevel are physical, so reach depends on the caller (tool printing a non-physical path).")
v("M0 D3 shell action printing $PWD/src/a.py keeps absolute path",C,
 "crates/forge-check/src/exec/shell.rs:134 `job.unit.repo_path(path.trim_start_matches(\"./\"))`; exec/mod.rs:188 `if self.dir.is_empty() || Path::new(path).is_absolute() { path.to_owned() }`",
 "UnitData::repo_path returns an absolute path unchanged, action::repo_path strips the root.")
v("M0 D4 cwd reached through a symlink: exec.rs rel '' while reach_dir 'pkg'",R,
 "crates/forge-core/src/world/env.rs:75 `let cwd = std::env::current_dir().ok();`; crates/forge-app/src/project.rs:45 `world.git.toplevel(&cwd)`",
 "current_dir() is getcwd(), which returns the physical path, and git --show-toplevel prints the real path; both sides are physical, so the stated symlink input cannot occur through the product's Env (only via Env::from_vars).")
v("M0 D5 path outside the root: relative_to None; exec.rs ''; activate absolute text; action::repo_path absolute kept",C,
 "exec.rs:51 `.unwrap_or_default()`; activate.rs:56 `.unwrap_or(env)`; action.rs:187 `return path.to_owned();`",
 "Four different answers for the same outside path; exec.rs takes cwd outside the repo (CLAUDE_PROJECT_DIR chosen first, project.rs:43) as the root unit.")
v("M0 D6 non-UTF-8 name: relative_to None; reach_dir/served/project_rel lossy U+FFFD",C,
 "relpath.rs:10 `rest.to_str()?`; capability.rs:22 `to_string_lossy()`; served.rs:35 `to_string_lossy()`; python/types.rs:397 `to_string_lossy()`",
 "Code read.")
v("M1 absolute path of a path a call names: Context::absolute, pre::absolute, events::absolute_path, package::inside, resolve are one question",C,
 "crates/forge-guard/src/context.rs:74-77; crates/forge-app/src/hook/decide/pre.rs:41-44 (resolve, fallback events::absolute_path); events.rs:169-172",
 "pre::absolute is Context::absolute line for line (its fallback is the same normalize(cwd.join)).")
v("M1 D1 Edit '~/notes.md': events::absolute_path -> <cwd>/~/notes.md, repo_path None, mirror copies a non-existent file",R,
 "events.rs:170-171 `normalize_lexically(&if p.is_absolute() { p } else { ctx.scope.cwd.join(p) })`; events.rs:176 `relative_to(root, &absolute_path(..))`; pre.rs:254 mirror only when `repo_path(..).is_none()`",
 "With the call's cwd inside the repository (the usual case) <cwd>/~/notes.md IS under the root: repo_path gives Some(\"~/notes.md\") (a bogus repository path), not None, and nothing is mirrored. The two readings do differ, but not as stated (see missed).")
v("M1 D2 Edit ~/proj/pyproject.toml, root /home/u/proj: matchers see pyproject.toml; repo_path None",R,
 "context.rs:75 resolve expands `~`; events.rs:176 relative_to(root, <cwd>/~/proj/pyproject.toml)",
 "With cwd /home/u/proj the forge-app side gives \"~/proj/pyproject.toml\", not None; the difference exists but the stated answer is wrong.")
v("M1 D3 relative 'a.txt' with cwd /r/sub: permission path_matches joins to the root",R,
 "crates/forge-guard/src/permission.rs:158-159 `if p.is_absolute() {..} else { root.join(p) }`; only caller crates/forge-guard/src/guard.rs:261 `PermissionCall::File(*tool, &abs.to_string_lossy())`",
 "path_matches is only ever reached with an absolute path; the relative branch is dead, so no input produces the difference (the ledger's own F23 says so).")
v("M1 D4 '$X/a': Context::absolute -> <cwd>/$X/a; package::inside -> unknown, taken as inside",C,
 "relpath.rs:41 `None if word.contains('$') => return None`; context.rs:76 `.unwrap_or_else(|| normalize_lexically(&self.cwd.join(path)))`; package.rs:140 `.is_none_or(|p| p.starts_with(ctx.root))`",
 "Code read.")
v("M2 lexical normal form: served::normal is a copy of normalize_lexically",C,
 "crates/forge-tools/src/served.rs:138-150 `ParentDir => { out.pop(); }` vs relpath.rs:55-61",
 "Same question.")
v("M2 D '../a': normalize_lexically -> ../a; served::normal -> a",C,
 "served.rs:144 `out.pop()` on an empty PathBuf; relpath.rs:60 `_ => out.push(c)`",
 "Function-level difference; only reached with cwd.join(f) (absolute) at served.rs:35, where both agree, as the ledger says.")
v("M3 clean relative path under a root: normalize_rel, FileView::path and place::check answer one question",C,
 "relpath.rs:16; crates/forge-sdk/src/files.rs:46-52; crates/forge-apply/src/place.rs:43-54",
 "All decide whether a relative path stays under its root; normalize_rel also normalises.")
for d,ans in [("'./a'","normalize_rel a; FileView accepts (CurDir allowed); place::check refuses ('.' segment)"),("'a//b'","Path::components collapses '//' so FileView accepts; place::check refuses the empty segment"),("'a/../b'","FileView refuses ParentDir; place::check refuses '..'; normalize_rel gives b"),("'a\\\\b'","place.rs:47 refuses a backslash; FileView and normalize_rel accept")]:
    v(f"M3 D {d}",C,"files.rs:48 `!matches!(c, Component::Normal(_) | Component::CurDir)`; place.rs:47-51",ans)
v("M4 directory of a relative path: five implementations",C,
 "relpath.rs:69-71; crates/forge-check/src/catalogue.rs:67 `path.rsplit_once('/').map_or(\"\", |(d, _)| d)`; crates/forge-model/src/files.rs:231 `path.rfind('/')`; crates/forge-tools/src/config/mod.rs:45 parent; crates/forge-apply/src/desired/tools.rs:109 inline",
 "Same question.")
v("M4 D1 'a/b/': relpath a; the copies a/b",C,"relpath.rs:70 `path.trim_end_matches('/')`; catalogue.rs:68 no trim","Function-level; repository file paths never end in '/', so no product input today (see F73).")
v("M4 D2 '': dir_of ''; config::parent None",C,"config/mod.rs:46-48 `if dir.is_empty() { return None; }`","parent is used as the walk's stop; same question, different answer.")
v("M4 D3 forge-check exec uses core dir_of while forge-app catalogues use catalogue::dir_of",C,
 "crates/forge-check/src/exec/files/sets.rs:14 `pub(super) use forge_core::relpath::{dir_of, join}`; crates/forge-app/src/catalogue.rs:7, pack/catalogue.rs:3, hook/runtime/catalogues.rs:6 `use forge_check::catalogue::dir_of`",
 "Two owners in one run; they disagree only for a trailing '/', which no file path has.")
v("M5 file name of a path: drift, all agree",C,"crates/forge-check/src/exec/files/sets.rs:17 `p.rsplit_once('/').map_or(p, |(_, n)| n)`; crates/forge-guard/src/line/mod.rs:250 `s.rsplit('/').next().unwrap_or(s)`; place.rs:79","Same answers for every input; basename has no caller outside forge-guard.")
v("M6 directories at and above: same question across the listed walks",C,
 "relpath.rs:74; crates/forge-model/src/units.rs:242; crates/forge-check/src/exec/files/forbidden.rs:161; crates/forge-app/src/servers.rs:335; crates/forge-app/src/environments.rs:272; crates/forge-guard/src/decider/ephemeral.rs:107; crates/forge-launcher/src/pin.rs:74",
 "All enumerate a directory's ancestors; catalogue::in_reach (catalogue.rs:77) is an 'is X at or above Y' test, a different question (it belongs with M9), not an ancestor list.")
v("M6 D1 'a/b/c': relpath [a/b/c,a/b,a,'']; units.rs [a/b,a,'']; forbidden [a,a/b]",C,"units.rs:243 `dir.match_indices('/')...rev().chain(once(\"\"))`; forbidden.rs:162-163","Code read.")
v("M6 D2 units.rs ancestors('') -> ['']",C,"units.rs:243 match_indices empty, chain(once(\"\"))","Code read.")
v("M6 D3 'a/b/': relpath [a/b/,a,'']; servers::up [a/b/,a/b,a,'']",C,"servers.rs:336 `successors(Some(dir), |d| d.rsplit_once('/')...)`","rsplit_once on 'a/b/' gives 'a/b'.")
v("M6 D4 stop rules differ (ctx.root or .git; .git; git toplevel)",C,"ephemeral.rs:118 `if d == ctx.root || ctx.world.exists(&d.join(\".git\")) || !d.pop()`; pin.rs:81 `if dir.join(\".git\").exists()`; scope.rs:97 `take_while(|d| d.starts_with(top))`","Code read.")
v("M7 D1 scope::nearest prefers forge.lock over every ancestor before forge.yaml",C,"crates/forge-app/src/hook/scope.rs:96-97 `PROJECT_FILES.iter().find_map(|f| start.ancestors()...find(|d| d.join(f).is_file()))`","Preference first, distance second: /r/forge.lock wins over /r/sub/forge.yaml.")
v("M7 D2 launcher find_lock returns None when no .git is met",C,"pin.rs:74-86 `return found` only inside `if dir.join(\".git\").exists()`, else `None`","Spec'd (12.20 'outside a git repository nothing is pinned') but still a third stop rule.")
v("M8 repository of the working directory decided three ways",C,"project.rs:55-58; scope.rs:107-123; crates/forge-launcher/src/lib.rs:72-76","Same question.")
v("M8 D1 forge.yaml only in /r/sub: hooks root /r/sub, CLI root /r",C,"scope.rs:115 `let root = nearest(&start, &top)?;` vs project.rs:58 `world.git.toplevel(&cwd)`","Different RepoIds, so different state for the same repository.")
v("M8 D2 CLAUDE_PROJECT_DIR=/a, envelope cwd /a/nested: hooks /a/nested, exec/activate /a",C,"scope.rs:108-109 `cwd.or_else(|| world.env.claude_project_dir())` vs project.rs:56 `claude_project_dir().or_else(|| world.env.cwd()..)`","Opposite precedence.")
v("M8 D3 relative CLAUDE_PROJECT_DIR and no cwd: launcher no start; forge-app passes it raw",C,"lib.rs:75 `(Some(dir), None) => Some(dir).filter(|d| d.is_absolute())`; env.rs:159-160 `self.path_var(\"CLAUDE_PROJECT_DIR\")` (no absolute filter, unlike home_dir)","Code read.")
v("M9 whether a path is at or under a directory: all 15 are one question",R,
 "place.rs:74 / cache.rs:50 / discard.rs:56 / launch.rs:175 / exec/mod.rs:293 (equal counts) vs steps.rs:153 `d != top && ..`, propose.rs:324, units.rs:122, facts.rs:344, parts.rs:109, keys/tree.rs:97 (strictly below)",
 "Two questions are merged: 'at or under' and 'strictly below' (units under a unit, a member below a selected one). Within each group they are copies; the 'equal' difference is between the two questions, not a drift.")
v("M9 D1 dir '' and path 'a': cache/discard/served/launch/exec true; place is_under false; condor/support skipped false",C,
 "place.rs:75 `self.rel == dir || self.rel.strip_prefix(dir).is_some_and(|r| r.starts_with('/'))` ('' -> 'a' not '/'); condor.rs:212 `f.starts_with(&format!(\"{d}/\"))`; served.rs:153 `d.is_empty() ||`",
 "Same question ('at or under'), different answers for the root.")
v("M9 D2 path equal to dir: Units::of_path('pkg') root unit while Launches::unit_of('pkg') 'pkg'",C,
 "units.rs:124 `!u.dir.is_empty() && path.strip_prefix(u.dir.as_str()).is_some_and(|r| r.starts_with('/'))`; launch.rs:175 `rel == d.as_str() ||`",
 "Answers as stated, but of_path takes a file path and unit_of a directory; a file path never equals a unit directory, so this is not an observable defect.")
v("M10 repository path of a unit-relative path: 16 joins are one question",C,"relpath.rs:84; exec/mod.rs:188; forge-model/src/files.rs:220; forge-apply/src/setup/mod.rs:103; config/mod.rs:37; pipeline.rs:291; keys/tree.rs:136,145; functions/tests.rs:243; locks.rs:187","Same question; the absolute ones (pipeline.rs:205, audit.rs:148,231) are the absolute form of the same join.")
v("M10 D1 ('pkg',''): relpath pkg; repo_path and setup::join 'pkg/'; files::join and config::join pkg",C,"exec/mod.rs:192 `format!(\"{}/{path}\", self.dir)`; setup/mod.rs:104 `format!(\"{dir}/{rel}\")`; files.rs:224 `else if rel.is_empty() { base.to_owned() }`","Code read.")
v("M10 D2 ('','./uv.lock'): relpath uv.lock; files::join ./uv.lock",C,"files.rs:221-222 `if base.is_empty() { rel.to_owned() }`","Code read.")
v("M10 D3 ('pkg','./ruff.toml'): config::join pkg/./ruff.toml",C,"config/mod.rs:27 `(false, false) => format!(\"{dir}/{name}\")`","Code read.")
v("M10 D4 ('pkg','/abs/x'): relpath pkg/abs/x; repo_path /abs/x; files::join pkg//abs/x",C,"relpath.rs:85 filter empty segments; exec/mod.rs:189 absolute kept; files.rs:226","Code read.")
v("M11 unit-relative path of a repository path: 8 implementations, one question",C,"exec/mod.rs:180; exec/files.rs:52 rel_of; sdk action.rs:171 in_unit; jobs.rs:275; once.rs:39; hook/runtime/mod.rs:307; steps.rs:203; units.rs:190","Same question.")
v("M11 D1 dir pkg, path other/a.py: relative/in_unit/jobs keep 'other/a.py'; rel_of None",C,"exec/mod.rs:184 `.map_or_else(|| path.to_owned(), ..)`; files.rs:59 `.map(str::to_owned)`","Code read.")
v("M11 D2 dir pkg, path /abs/a: relative -> /abs/a; rel_of None",C,"exec/mod.rs:181 absolute kept; files.rs:53 `if path.starts_with('/') { return None; }`","Code read.")
v("M11 D3 unit app, root file lib/a.py changed: in_unit keeps lib/a.py, is_changed true for app/lib/a.py",C,
 "crates/forge-sdk/src/action.rs:171-174 `Some(r) if !dir.is_empty() && !p.starts_with('/') => r.to_owned(), _ => p.clone()`; caller crates/forge-check/src/exec/action/code.rs:138 `c.in_unit(&unit.dir)`",
 "The extension's Change mixes repository paths with unit paths of the same text.")
v("M12 path shown relative to the repository: four renderers",C,"crates/forge-guard/src/context.rs:65; crates/forge-capabilities/src/digest.rs:89; forge-apply/src/desired/mod.rs:244; activate.rs:56","Same question.")
v("M12 D1 root itself: shown 'the repository root'; Places::show '.'",C,"context.rs:67 `Ok(r) if r.as_os_str().is_empty() => \"the repository root\"`; digest.rs:93 `if r.is_empty() { \".\" }`","Code read.")
v("M12 D2 /repo/a/../../etc/hosts: Places::show a/../../etc/hosts",C,"digest.rs:92 `p.strip_prefix(self.root)` without normalisation","Code read.")
v("M12 D3 path under $HOME outside the repo: Places::show ~/x; Context::shown absolute",C,"digest.rs:96-97 `format!(\"~/{}\", ..)`; context.rs:69 `Err(_) => p.display()`","Code read.")
v("M13 physical form of a path that may not exist: canonical_parent copies Home::physically",C,"crates/forge-app/src/hook/runtime/mod.rs:61-66; crates/forge-core/src/world/home.rs:311-327","Same question; one level vs deepest existing ancestor.")
v("M13 D /var/folders/x/new/sub/f two levels under a symlinked temp dir: outside_area Elsewhere for a Scratch file",C,
 "mod.rs:406-409 `path.starts_with(dir) || dir.canonicalize().is_ok_and(|d| path.starts_with(&d) || canonical_parent(path).starts_with(&d))`",
 "Holds with the temp dir given physically (TMPDIR=/private/var/folders/x) and the path written through the link (/var/folders/x/new/sub/f): the lexical test fails, canonical_parent cannot resolve new/sub and returns the path. With the stated orientation (temp dir /var/..., path /var/...) the lexical starts_with already answers Scratch.")
v("M14 is_executable: three verbatim copies",C,"crates/forge-core/src/fs.rs:58-60; crates/forge-app/src/exec.rs:123-126; crates/forge-guard/src/context.rs:30-33","Identical bodies `std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)`.")
v("M15 first executable on the search path: copies",C,"env.rs:128; crates/forge-tools/src/runner.rs:36; exec.rs:112; wiring.rs:300; crates/forge-app/src/apply/ask.rs:40","Same question.")
v("M15 D1 non-executable 'claude' earlier on PATH: ask.rs picks it, then 'Claude Code not found'",C,"ask.rs:40 `.find(|p| p.is_file())`; ask.rs:44-48 `.ok().filter(|o| o.status.success())` then `None => Err(\"Claude Code not found ..\")`","Code read.")
v("M15 D2 'bin/x': find_executable joins; SearchPath::find None",C,"env.rs:129 `d.join(name)`; runner.rs:37 `if name.contains('/') { return None; }`","Code read.")
v("M15 D3 launch root on PATH: Env::find_executable returns Forge's launcher",C,"env.rs:129 no filter; exec.rs:117 and wiring.rs:300 `!d.starts_with(&launchers)`","Code read.")
v("M16 bytes of a file, none when absent: copies",C,"project.rs:252; hook/store.rs:145; forge-capabilities/src/store.rs:128; log.rs:98; config.rs:71; forge-sdk/src/files.rs:55; forge-apply/src/write.rs:71; record.rs:370","Same 'NotFound -> None' question.")
v("M16 D1 path is a directory: write.rs current Ok(None), others error",C,"write.rs:74 `matches!(e.kind(), NotFound | IsADirectory) => Ok(None)`","Code read.")
v("M16 D2 invalid UTF-8: write.rs lossy; capabilities/sdk/record InvalidData; project.rs bytes",C,"write.rs:73 from_utf8_lossy; store.rs:129 read_to_string; record.rs:371 read_to_string; project.rs:253 std::fs::read","Code read.")
v("M17 D1 invalid UTF-8: change::text/ecosystems/sdk sync lossy; FileView and lsp formatting error; overlay left out",C,"change.rs:147-149; crates/forge-ecosystems/src/lsp.rs:254; crates/forge-sdk/src/lsp.rs:132-133 lossy; lsp.rs:238 `std::fs::read_to_string(f)`; files.rs:57; run/base.rs:213 `read_to_string(..).ok()?`","Code read.")
v("M17 D2 EACCES: change::text None; FileView and sync error",C,"change.rs:148 `.ok()`; files.rs:60 `Err(source) => Err(SdkError::Io ..)`; lsp.rs:132 map_err","Code read.")
v("M18 D1 verdicts log created with the umask while it holds tool inputs; capability log 0600",C,
 "crates/forge-app/src/hook/runtime/effects.rs:29 `OpenOptions::new().create(true).append(true).open(path)` (no mode); verdict line crates/forge-app/src/hook/decide/agents.rs:44-51 includes `review.input`; forge-capabilities/src/log.rs:82 `.mode(FILE_MODE)`",
 "Code read.")
v("M18 D2 missing parent: debug.rs drops; server.rs ignores create error then None; effects/log error",C,"crates/forge-core/src/world/debug.rs:16; crates/forge-services/src/server.rs:126-129 `let _ = std::fs::create_dir_all(dir);` .. `.ok()`","Code read (effects and log.rs create the dir first, then error).")
v("M18 D3 two hooks appending at once: effects::append interleaves lines of a batch",R,
 "effects.rs:74-75 `Effect::LogVerdict(line) => append(.., &[line])`; :86-88 Export appends to CLAUDE_ENV_FILE",
 "The verdicts log is always appended one line per call, so nothing interleaves there; only CLAUDE_ENV_FILE gets several lines, and that is Claude Code's file, not a shared Forge log.")
v("M19 atomic write of a file: copies",C,"fs.rs:34; crates/forge-model/src/ports.rs:108-115; crates/forge-app/src/self_update.rs:86-88; http.rs:275-296; socket.rs:31; provision/path.rs:45","Same question (write aside then rename).")
v("M19 D1 failed memory write dropped silently",C,"ports.rs:113 `if written.and_then(..rename..).is_err() { let _ = std::fs::remove_file(&aside); }`","Code read; documented best-effort.")
v("M19 D2 two threads keeping the memory share .memory.<pid>",C,"ports.rs:111 `dir.join(format!(\".memory.{}\", std::process::id()))`","Code-level; whether one process keeps twice concurrently was not traced.")
v("M19 D3 downloaded asset 0600 vs write_atomic Keep 0666-umask",C,"http.rs:282 `tempfile::NamedTempFile::new_in(dir)` (0600) then persist; fs.rs:44 `bits.unwrap_or(0o666)`","Code read.")
v("M20 D an existing entry: base_tree::link EEXIST; socket::link and provision replace",C,"crates/forge-check/src/base_tree.rs:92-96 `std::os::unix::fs::symlink(to, at)`; socket.rs:38-41 temp + rename; provision/path.rs:44-46 persist","socket::link has no caller (dead).")
v("M21 file written with directories made: drift",C,"tflint.rs:155; change.rs:108-112 create_dir_all + std::fs::write; fs.rs:64-77","Same question; only write_atomic is atomic.")
v("M22 D <state>/user created 0755, only selector 0700",C,"crates/forge-capabilities/src/store.rs:110-111 `create_dir_all(&self.dir)` then `set_permissions(&self.dir, ..DIR_MODE)`; hook/store.rs:134 `DirBuilder::new().recursive(true).mode(PRIVATE_DIR)`; home.rs:289-290 selector_dir = user/selector","Code read.")
v("M23 lock file opened for a lock: same OpenOptions in three places",C,"crates/forge-services/src/lock.rs:19-23 `File::options().create(true).truncate(false).write(true)`; hook/store.rs:184-190 same; crates/forge-core/src/release.rs:41","Drift as stated (a fourth opener was missed, see missed).")
v("M24 D a store entry that is a link: effects::modified uses the link's time",C,"effects.rs:100-104 `std::fs::symlink_metadata(path)`; ports.rs:57 `std::fs::metadata`","Code read.")
v("M25 identity of a file: five definitions",C,"memory.rs:20 + ports.rs:56 (len, mtime ns, ctime ns, inode, mode); versions.rs:26 (whole-second mtime); launch.rs:126 (mtime s.ns); environments.rs:298 `format!(\"{}:{}\", m.size(), m.mtime())`; reach.rs:15","Same question.")
v("M25 D1 uv.lock rewritten twice within a second, same size: environments inputs unchanged",C,"environments.rs:300 `m.mtime()` (seconds)","Code read.")
v("M25 D2 executable replaced, same size, same second: versions Identity unchanged",C,"versions.rs:33-37 `link.mtime()` .. `real.mtime()` (seconds)","Code read.")
v("M25 D3 dist reinstalled in place: reach's directory stamp may not change",U,"crates/forge-ecosystems/src/python/reach.rs:15 `(m.len(), m.modified().ok())`","Depends on how the installer rewrites the dist-info directory; not shown to happen.")
v("M26 D 64 uppercase hex: Sha256Hex::parse Ok; record is_hash refused",C,"crates/forge-apply/src/record.rs:237-238 `(b'a'..=b'f').contains(&b)`; hash.rs:33 ascii_hexdigit then lowercased","Code read.")
v("M27 D1 non-UTF-8 repository path: harness hashes lossy display()",C,"crates/forge-tests/src/state.rs:16-17 `sha256_hex(physical.display().to_string())`; home.rs:34 `as_encoded_bytes()`","Code read.")
v("M27 D2 root that cannot be canonicalised: harness hashes the given path",C,"state.rs:16 `root.canonicalize().unwrap_or_else(|_| root.to_path_buf())`; home.rs:29 `root.canonicalize()?`","Code read.")
v("M27 D3 two forge-*.sock in TMPDIR: harness takes the first",C,"state.rs:92-97 `.find(|path| .. re.is_match(n))`","Code read.")
v("M28 paths never part of a change: snapshot left_out and condor copy is_forges_own",C,"crates/forge-model/src/files.rs:15-20; crates/forge-app/src/hook/snapshot.rs:19-21; condor.rs:278-286","Same family of question; left_out is the snapshot's exclusion (09.35), a narrower rule.")
v("M28 D1 uncommitted .forge/rules/x.yaml: never part of a change, yet copied into the turn base and tree hash",C,"snapshot.rs:20 `path.starts_with(\".git/\") || path.starts_with(\".claude/worktrees/\")`; files.rs:20","Code read.")
v("M28 D2 .claude/agents/hook.py: condor scans it",C,"condor.rs:281-286 anchors .git, .claude/worktrees, .forge only","Code read.")
v("M28 D3 a/b/.forge/x.py scanned by condor",U,"condor.rs:280 `[format!(\"{r}/{d}/*\"), format!(\"{r}/*/{d}/*\")]`","Whether condor's `*` crosses '/' decides it; condor's glob dialect was not checked.")
v("M29 D OUTPUT_DIRS not tied to FORGE_LAYERS/PERSONAL_LAYERS",C,"crates/forge-app/src/hook/cache.rs:26 `const OUTPUT_DIRS: &[&str] = &[\"tools\", \"personal\"];`; config/mod.rs:19,21","Drift as stated.")
v("M30 D1 rule state keeps '/' (nested) while calls flatten",C,"crates/forge-check/src/exec/shell.rs:204 `exec.rules_state.join(job.rule.id.as_str())`; tool.rs:96 `.replace('/', \"-\")`","Code read; worse than two encodings, see missed (a rule's state directory holds another rule's).")
v("M30 D2 spec 12.44 Formats omits launch/<tool>/, <repo-id>/memory, <repo-id>/activation.json",C,"spec/12-distribution.md:185-227 (no launch/, memory or activation.json rows); home.rs:200,234; activate.rs:109","Code and spec read; launch.json is missing too (see missed).")
v("M31 D plan_key re-derives project.json and reads 'key' untyped",C,"exec.rs:67-70 `plan_cache_dir(Some(repo)).join(\"project.json\")` .. `plan.get(\"key\")`; cache.rs:406 `dir.join(format!(\"{level}.json\"))`","Drift as stated.")
v("M32 D remove.rs takes <state>/<any dir>/record.toml with a fake '/' root",C,"crates/forge-app/src/remove.rs:38-42 `d.path().join(\"record.toml\")` .. `Bases::project(PathBuf::from(\"/\"), ..)`","Code read.")
v("M33 D shared record literal twice; 'applied' decided by existence in the hook scope",C,"crates/forge-launcher/src/pin.rs:13 `const LOCK_FILE: &str = \"forge.lock\";`; place.rs:225; scope.rs:117 `root.join(SHARED_RECORD).is_file() ||`","Code read.")
v("M34 D1 forge.lock with claude_code_min before forge: forge-apply reads it, launcher NoPin",C,"pin.rs:97-100 first non-comment line must be `forge = ..`; record.rs:378 `toml::from_str`","Code read; the launcher follows 12.21's 'first key' rule, forge-apply does not enforce it.")
v("M34 D2 escaped backslash: harness unescapes only \\\"",C,"crates/forge-tests/src/record.rs:28 `v.replace(\"\\\\\\\"\", \"\\\"\")`","Code read.")
v("M35 D split_nul drops empty records; BashTrees::changed keeps them",C,"git.rs:158-160 `.filter(|s| !s.is_empty())`; snapshot.rs:237-245 `.chunks(2)`","Code read.")
v("M36 D1 modified submodule: status_paths lists it; scan leaves it out",C,"git.rs:211 no --ignore-submodules; snapshot.rs:56 `\"--ignore-submodules=all\"`","Code read.")
v("M36 D2 uncommitted name with a newline: scan drops it",C,"snapshot.rs:75 `paths.retain(|p| !left_out(p) && !p.contains('\\n'))`","Code read.")
v("M36 D3 .git/x or .claude/worktrees/x: scan drops, status_paths keeps",R,"snapshot.rs:20; git.rs:211","git status never lists paths inside .git, so the '.git/x' half has no input; only the .claude/worktrees/ half holds.")
v("M37 D BashTrees::invocation repeats the -c flags and GIT_OPTIONAL_LOCKS",C,"snapshot.rs:187-191 `.args([\"-c\", \"core.quotePath=false\", \"-c\", \"maintenance.auto=false\"])` .. `.env(\"GIT_OPTIONAL_LOCKS\", \"0\")`; git.rs:97-102","Code read.")
v("M38 D raw rev-parse HEAD in judge.rs",C,"crates/forge-app/src/pack/judge.rs:166 `git.run(&[\"rev-parse\", \"HEAD\"])`; git.rs:226 head()","Drift; reached only after a commit.")
v("M39 D linked worktree: recovery message names .git/forge-unstaged.patch, patch is under the worktree's git dir",C,"crates/forge-check/src/writes.rs:19-23 `rev-parse --git-dir` .. `dir.join(PATCH)`; writes.rs:28 `\"unstaged edits are kept in .git/{PATCH}; put them back with `git apply .git/{PATCH}`\"`","Code read.")
v("M40 D place_ignored trims '/' itself",C,"base_tree.rs:195 `String::from_utf8_lossy(f).trim_end_matches('/')`","Code read.")
v("M41 lines changed between two texts: locks.rs copies lines::hunks",C,"crates/forge-core/src/lines.rs:10-15; crates/forge-check/src/functions/locks.rs:109-112","Same algorithm and postprocess.")
v("M42 is_added: snapshot_stale copy",C,"crates/forge-extensions/src/typescript/snapshot_stale.rs:109 `added.iter().any(|r| r.0 <= l && l <= r.1)`; action.rs:188","Agree today.")
v("M43 D outside-repository path /tmp/x.py: Moments::base joins to itself",C,"crates/forge-check/src/functions/mod.rs:109-110 `read(&c.base_copies.join(path))`; action.rs:155 `trim_start_matches('/')`","Path::join with an absolute path replaces the base; reachability (an engine function on an outside change) not traced.")
v("M44 D1 unchanged a.py: text_at_base and Call::before give its text; engine base() None",C,"functions/mod.rs:108-110; change.rs:184-188; support/mod.rs:149-154","Function-level difference; no engine function calls base() on an unchanged path today (tests.rs:250, locks.rs:151,156 pass changed paths), see F90.")
v("M44 D2 base copy with invalid UTF-8: text_at_base lossy; Call::before error; overlay left out",C,"change.rs:147-149 lossy; files.rs:57 read_to_string; run/base.rs:213 `read_to_string(..).ok()?`","Code read.")
v("M45 whether the base had a path: Moments::existed copy",C,"functions/mod.rs:113-119; change.rs:192-197","Agree today.")
v("M46 D unsorted changed: is_changed binary search misses",C,"action.rs:160 `self.changed.binary_search_by(..)`; functions/mod.rs:124 linear","Product always sorts (change.rs:368,127; action.rs:176); reached by hand-built Changes only.")
v("M47 D a changed file a fix deleted: Change.existing still lists it, Tree::existing not",U,"files.rs:110 `self.changed.iter().filter(|p| self.exists(p))`; change.rs:136-139 take_in removes from existing on a read error","A fix's deletion taken in through take_rewrites updates Change.existing; the stated gap needs a deletion that is not recorded in `rewrote`, not shown.")
v("M48 two Coverage types and three 'whole' predicates",C,"change.rs:153 Coverage {Whole(files), Change}; action.rs:196 Coverage {Whole, Change}; files.rs:72 `self.change.is_none()`","Agree today.")
v("M49 D import-linter with a module generated into an untracked, non-ignored file: engine base tree has it, extension's does not",R,
 "crates/forge-extensions/src/python/whole.rs:105-121 writes `files` (the unit listing) via call.before; base_tree.rs:176-180 copies ls-files tracked+untracked",
 "An untracked, non-ignored file is a repository file (03.14) and so in the unit's listing the extension copies. The copies do differ, but for ignored files (generated into an ignored dir, environments) and excluded/outside-unit files (see missed).")
v("M50 D1 whole.rs counts the base's findings in deleted files ('moved code'); the engine has no such rule",C,"whole.rs:51-63 `moved` map over `gone(path)`","Code read.")
v("M50 D2 base tree cannot be built: compare_keyed 'all of it counts'; compare_with_base 'only those in the changed files count' for Diagnostics",C,"crates/forge-check/src/run/base.rs:146 `not_compared(change, job, &why, \"all of it counts\")`; base.rs:89-93","Code read.")
v("M51 D take_in skips Ground::judged",C,"change.rs:121-129 no judged(); change.rs:214 judged() used by coverage()","Code read.")
v("M52 D1 rule a/b in unit c and rule a in unit b/c share calls/a-b-c-<tool>-<op>",C,"crates/forge-check/src/exec/action/tool.rs:96-97 `job.rule.id.as_str().replace('/', \"-\")` .. `job.unit.dir.replace('/', \"-\")`","Code read.")
v("M52 D2 code.rs gives calls/x-y-z to both",C,"code.rs:140-144","Code read.")
v("M53 D1 pack github/actions and bundled github-actions write the same norms file",C,"crates/forge-apply/src/desired/norms.rs:21 `format!(\"forge-{}\", pack.replace('/', \"-\"))`","No load-time collision check found.")
v("M53 D2 session id 'a/b': host sanitises, PathComponent refuses",C,"crates/forge-app/src/host/wire.rs:59-63 safe; crates/forge-core/src/ids.rs:122-128 check_component","Code read.")
v("M54 D version cache get repeats answer",C,"crates/forge-tools/src/versions.rs:91-99 vs :107-115","Same body.")
v("M55 D1 kept_by {environment.packages}/.*.pth: launch identities (hidden skipped) match nothing",R,
 "crates/forge-core/src/glob.rs:23 `A wildcard never matches a segment starting with '.'; such a segment must be written literally` and :255 the guard only `if seg_start && self.dialect.hidden == Hidden::Skipped`; launch.rs:141 `Glob::new(name, Dialect::FILES)`",
 "'.*.pth' starts with a literal '.', so no guard applies and Dialect::FILES matches '.x.pth'. The dialects do differ, but not for this input.")
v("M55 D2 docker pattern a*b*: matching takes the second '*' literally",C,"crates/forge-ecosystems/src/docker/mod.rs:71-80 `pattern.split_once('*')` then ends_with(post)","Code read.")
v("M56 D1 '{.venv,venv}': has_wildcard true; is_pattern false",C,"glob.rs:168 `['*', '?', '[', '{']`; crates/forge-packs/src/model/environment.rs:77 `['*', '?', '[']`","Code read.")
v("M56 D2 'cfg/{a,b}.yml' kept by a launch: one literal path",C,"launch.rs:136 `name.contains(['*', '?', '['])`","Code read.")
v("M57 polarity prefix: drift",C,"glob.rs:204; crates/forge-packs/src/load/globs.rs:10-15; crates/forge-check/src/exec/files/sets.rs:43-46","Agree today.")
v("M58 D matching ['*.py','!test_*.py'] excludes nothing",R,
 "spec/04-rules-and-policies.md:230,635 `matching` (globs) vs `files` (globs, `@role`, `!`); crates/forge-packs/src/model/files.rs:98-105",
 "`matching` is specified as plain globs, without '!'; it is not the same list language as Globs::new. What is true is that a '!' entry is accepted silently instead of refused at load (see missed).")
v("M59 D1 call matcher files ['@no-such-role'] loads and never matches; patterns() refuses",C,"crates/forge-packs/src/model/guard.rs:227-236 RoleName::parse only; globs.rs:53-56 `no role {role} is loaded`","No role check for call-matcher files found in forge-packs/src/load.")
v("M59 D2 '!@r': guard Files -> exclude glob for literal '@r'",C,"guard.rs:230 `f.strip_prefix('@')` before any '!' handling, then Globs::new splits '!'","Code read.")
v("M60 D1 ci globs ['*.yml','!ci.yml']: published() true",C,"crates/forge-model/src/facts.rs:363 `p.ci.entries().iter().any(|e| files.hits(&e.glob, \"\", f))` (polarity ignored)","Code read.")
v("M60 D2 when_changed ['!a/*','a/b'], path a/b: is_match false; matches_patterns true",C,"crates/forge-check/src/run/jobs.rs:288-290 `if m { hit = polarity == Polarity::Include; }`","Code read; '!' in when_changed is parsed by patterns() though 04.76 lists only globs and @role.")
v("M61 name globs: comment_prefixes copies Matching::is_match",C,"crates/forge-packs/src/model/data.rs:260-264; files.rs:91-94","Agree today.")
v("M62 D1 symlinked pack file: build.rs leaves it out, source.rs reads it",C,"crates/forge-packs/build.rs:83 `else if kind.is_file()`; source.rs:215 `kind.is_file() || kind.is_symlink() && entry.path().is_file()`","Code read.")
v("M62 D2 symlink loop: files_below and find_named recurse forever",C,"crates/forge-tests/src/files.rs:27 `if path.is_dir() { out.extend(files_below(&path)); }`; fixtures.rs:208","Path::is_dir follows links.")
v("M63 D cd \"$HOME/$P\" -> Known(<home>/$P)",C,"crates/forge-guard/src/line/mod.rs:224 `if target.dynamic && !(s.starts_with(\"$HOME\") ..)`; relpath.rs:37-40 strip '$HOME/' then `home?.join(rest)` with no '$' check","Code read.")
v("M64 whether a directory holds an entry: activate.rs copies holds_entry",R,
 "spec/03-conditions-and-facts.md:150-151 03.71 `an environment found whose root holds the file holds`; crates/forge-packs/src/model/environment.rs:61 `The file a root holds when it can be activated`; holds_entry serves the `dir` way's `holds` (03.67: file, folder or pattern)",
 "Different fields with different specified meanings: activate.holds is a file by spec, so is_file answers it; no copy and no defect.")
v("M65 D HOME=relative/dir: docker reads relative/dir/.docker",C,"crates/forge-ecosystems/src/docker/socket.rs:44 `ports.var(\"HOME\").map(|h| Path::new(h).join(\".docker\"))`; env.rs:164 home_dir absolute only","Code read.")
v("M66 D non-UTF-8 file: Copies::text None",C,"crates/forge-tools/src/ops.rs:153 `std::fs::read_to_string(file).ok()?`; fs.rs:64-76 on bytes","Code read.")
v("M67 D install marker existence alone means installed",U,"crates/forge-app/src/pack/install.rs:130-133 `if !marker.is_file()`; directory named by a 64-bit hash prefix (:128)","The literal copy is real; the stated failure needs a 64-bit prefix collision, not a realistic input.")
v("M68 D bad source-file glob: parts notes it, deps silently none",C,"crates/forge-model/src/deps.rs:193-198 `glob.map(hits).unwrap_or_default()`; roles/parts.rs:80-85 notes.push","Code read.")
v("M69 settings files of a store: drift",C,"desired/mod.rs:189-203; record.rs:277-285","Agree today.")
v("M70 D serve.mcp files {serena.yml}: written then refused by the record reader",C,"desired/mod.rs:335-336 `self.owned(ArtifactPath::base(path)?, ..)`; record.rs:289-297 `in_dot_dir = rel.starts_with('.') && rel.contains('/')` -> `Forge writes no owned file there`","No load check found on McpServe.files paths (crates/forge-packs/src/model/tool_serve.rs:384-386).")
v("M71 cold-cache command written twice in the harness",C,"crates/forge-tests/src/state.rs:101-108; crates/forge-tests/src/session.rs:76-79","Same two calls.")
