from h import *
# V1/V13 symlink cwd
fix_f('repository path of an absolute path','DUP','crates/forge-app/src/capability.rs:15',
 {"input":"a cwd outside the repository root (project.rs picks CLAUDE_PROJECT_DIR before the cwd): exec.rs:51 rel '' (root unit's launch) where relative_to answers None"},
 "Refuted input (ver/g01 M0 D4, F44): crates/forge-core/src/world/env.rs:75 `let cwd = std::env::current_dir().ok();` is getcwd (physical) and the root comes from git's toplevel (physical), so a cwd reached through a symlink cannot occur; crates/forge-app/src/exec.rs:51 `cwd.strip_prefix(&root)...unwrap_or_default()` still turns a cwd outside the root into '' (ver/g01 missed11). Drift stays.",
 ["V1","V13"])
# V2,V3,V4 paths a tool call names
set_('paths a tool call names',{"differences":[
 {"input":"Edit file_path \"~/notes.md\" with the call's cwd inside the repository","answers":["crates/forge-app/src/hook/decide/pre.rs:41 and forge-guard context.rs:74: $HOME/notes.md","crates/forge-app/src/hook/decide/events.rs:169 absolute_path: <cwd>/~/notes.md, so repo_path gives Some(\"~/notes.md\"), a repository path that does not exist (post.rs and pre.rs then treat it as a repository file; nothing is mirrored)"]},
 {"input":"Edit of ~/proj/pyproject.toml with root /home/u/proj and cwd /home/u/proj","answers":["forge-guard behaviour matchers and internals: pyproject.toml in the repository","crates/forge-app/src/hook/decide/events.rs:175 repo_path: \"~/proj/pyproject.toml\" (a bogus repository path), so manifest_adds and the test-edit ask do not see pyproject.toml"]},
 {"input":"tool input {file_path: \"\", path: \"src\"}","answers":["crates/forge-app/src/host/wire.rs:85: drops the empty one, src","crates/forge-app/src/host/transcript.rs:7 and pack/policy.rs:100: take \"\""]},
 {"input":"\"$X/a\"","answers":["crates/forge-guard/src/context.rs:74 and pre.rs:41: <cwd>/$X/a (a literal path)","crates/forge-guard/src/decider/package.rs:135 inside: unknown, taken as inside"]}]},
 "ver/g01 refuted M1 D1/D2/D3. crates/forge-app/src/hook/decide/events.rs:170-176 `normalize_lexically(&if p.is_absolute() { p } else { ctx.scope.cwd.join(p) })` then `relative_to(root, &absolute_path(..))`: with the cwd inside the repository <cwd>/~/x IS under the root, so repo_path is Some(\"~/...\"), not None, and pre.rs mirrors only when repo_path is None. D3 dropped: crates/forge-guard/src/permission.rs:158-159 relative branch is only reachable with an absolute path (only caller guard.rs:261 `PermissionCall::File(*tool, &abs.to_string_lossy())`), already filed as DR5 smell permission.rs:158.",
 ["V2","V3","V4"])
fix_f('paths a tool call names','DUP','crates/forge-app/src/hook/decide/events.rs:169',
 {"input":"an Edit/Write call with file_path '~/notes.md' and the cwd inside the repository: the internals check sees $HOME/notes.md, while repo_path gives Some(\"~/notes.md\"), a repository path that does not exist, which post.rs:31,78,284 and pre.rs:173,186 treat as a repository file"},
 "ver/g01 refuted M1 D1: events.rs:176 `relative_to(root, &absolute_path(..))` of <cwd>/~/notes.md is under the root when the cwd is, so repo_path is Some(\"~/notes.md\") and the mirror (pre.rs:254, only when repo_path is None) copies nothing; the defect stands with the corrected consequence (ver/g01 missed0).",
 ["V2"])
fix_f('paths a tool call names','DUP','crates/forge-guard/src/context.rs:74',
 {"what":"Context::absolute and forge-app pre.rs absolute are the same function; events.rs absolute_path (used by repo_path for test edits and manifest adds) does not expand ~; package::inside resolves again. (permission.rs path_matches' relative branch is unreachable: its only caller passes an absolute path.)",
  "input":"root /home/u/proj, cwd /home/u/proj, Edit of ~/proj/pyproject.toml: behaviour matchers see pyproject.toml, forge-app manifest_adds/test-edit repo_path gives \"~/proj/pyproject.toml\""},
 "ver/g01 refuted M1 D2/D3: crates/forge-guard/src/context.rs:75 resolve expands `~`, events.rs:176 relative_to(root, <cwd>/~/proj/pyproject.toml) gives \"~/proj/pyproject.toml\", not None; permission.rs:158 `else { root.join(p) }` only reached with absolute paths (guard.rs:261).",
 ["V3","V4"])
# V5/V18 at or under
set_('whether a path is at or under a directory',{"differences":[
 {"input":"dir \"\" and path \"a\"","answers":["crates/forge-app/src/hook/cache.rs:50, crates/forge-guard/src/decider/discard.rs:56, crates/forge-tools/src/served.rs:153, crates/forge-tools/src/launch.rs:175, crates/forge-check/src/exec/mod.rs:293: true","crates/forge-apply/src/place.rs:74 is_under: false (latent: its only caller write.rs:101 passes FORGE_DIR)","crates/forge-extensions/src/python/condor.rs:212, support/mod.rs:190: false (skipped)"]},
 {"input":"path equal to dir (\"pkg\", \"pkg\")","answers":["place.rs:74, cache.rs:50, discard.rs:56, launch.rs:175, exec/mod.rs:293: true","crates/forge-tools/src/served.rs:153: false (folder itself excluded; latent: folders vs files)"]}]},
 "ver/g01 refuted M9 and F187: 'strictly below' is a separate question (record 'whether a path is strictly below a directory'), and no input shows a wrong answer today: crates/forge-apply/src/place.rs:74 `self.rel == dir || self.rel.strip_prefix(dir)...` is called only at write.rs:101 `deleted.is_under(Root::Base, FORGE_DIR)`; served.rs:152 `fn under(file: &str, folders: &[String])` takes files. Differences kept as latent drift (findings are already drift/smell).",
 ["V5","V18"])
# V6 effects append
none("V6","Refuted M18 D3 (batch lines interleaving) is not in the ledger. The RACE drift at crates/forge-app/src/hook/runtime/effects.rs:32 is another mechanism: `writeln!(f, \"{l}\")` writes the text and the newline separately, so two hooks appending one line each can interleave mid-line; the refutation (effects.rs:74-75 one line per call) does not address it.")
# V7 .git/x
set_('changed paths of the working tree',{"differences":[
 {"input":"a modified submodule vendor/lib","answers":["status_paths lists it (Stop without a turn judges it)","scan leaves it out of the turn base and the tree hash"]},
 {"input":"an uncommitted file whose name holds a newline","answers":["scan drops it","status_paths keeps it"]},
 {"input":".claude/worktrees/x","answers":["scan drops it","status_paths keeps it (forge-check then filters .git/.claude)"]}]},
 "ver/g01 refuted M36 D3 half: git status never lists paths inside .git (crates/forge-core/src/world/git.rs:211 status_paths runs `git status`), so the '.git/x' input does not exist; only .claude/worktrees/ holds (crates/forge-app/src/hook/snapshot.rs:20).",
 ["V7"])
none("V8","Already corrected: record 'base tree copy' difference and DUP defect crates/forge-extensions/src/python/whole.rs:105 now read 'a module generated into a git-ignored file, or one under an excluded role' (ver/g01 missed9), not the refuted untracked non-ignored file.")
# V9 .*.pth
fix_f('entries of a directory matching a one-name glob','DUP','crates/forge-tools/src/serve.rs:74',
 {"input":"a kept_by glob `{environment.packages}/*.pth` with a file .x.pth: serve.rs (Hidden::Matched) matches it, launch::identities (Dialect::FILES, hidden skipped) does not"},
 "ver/g01 refuted M55 D1: crates/forge-core/src/glob.rs:23 `A wildcard never matches a segment starting with '.'; such a segment must be written literally` and the guard applies only `if seg_start && self.dialect.hidden == Hidden::Skipped`, so `.*.pth` (literal '.') matches .x.pth in both. The dialects differ for a wildcard-led segment: serve.rs:68 `Dialect { hidden: Hidden::Matched }` vs launch.rs:141 `Glob::new(name, Dialect::FILES)`.",
 ["V9"])
# V10/V17 matching '!'
set_('glob list of written patterns',{"differences":[
 {"input":"guard call matcher files ['**/*.py', '!@generated']","answers":["crates/forge-packs/src/model/guard.rs:232: strips @ only at the start, so !@generated is an exclude glob of a file named @generated; files of role generated still match","crates/forge-packs/src/load/globs.rs:51: the same entry in a rule scope excludes the role"]}]},
 "ver/g01 refuted M58 D and F150: `matching` is specified as plain globs without '!' (spec/04-rules-and-policies.md:230,635 `matching` (globs) vs `files` (globs, `@role`, `!`)), so crates/forge-packs/src/model/files.rs:98-105 is not a copy of the exclusion-list language; the real gap (a '!' entry accepted instead of refused at load) is the GAP drift on record 'name glob list' at files.rs:98.",
 ["V10","V17"])
# V11/V12 activate holds
drop_f('activatable environments of the root unit','DUP','crates/forge-app/src/activate.rs:51',
 "ver/g01 refuted M64/F38: activate.holds is a file by spec (spec/03-conditions-and-facts.md:150-151 03.71 `an environment found whose root holds the file holds`; crates/forge-packs/src/model/environment.rs:61), so crates/forge-app/src/activate.rs:51 `if !env.join(&a.holds).is_file()` answers it; holds_entry serves the dir way's holds (03.67). Different question, no copy.",["V11","V12"])
drop_f('whether a directory holds an entry','DUP','crates/forge-app/src/activate.rs:51',
 "ver/g01 refuted M64/F38: activate.rs:51 `env.join(&a.holds).is_file()` answers 03.71 (`holds the file holds`), a different field from the dir way's holds (03.67) that environments.rs:371 holds_entry answers. Not a copy.",["V11","V12"])
# V14 F73
fix_f('directory of a relative path','DUP','crates/forge-check/src/catalogue.rs:67',
 {"what":"forge-check's catalogue::dir_of copies forge-core relpath::dir_of without the trailing-slash trim. forge-app imports this copy while forge-check's own exec and functions use the core one (latent: no product path ends with '/').",
  "input":"dir_of(\"src/lib/\") = \"src/lib\" here, \"src\" in forge-core (not a product input: callers pass catalogue entries and edited file paths)"},
 "ver/g01 refuted F73 as a defect: crates/forge-check/src/catalogue.rs:67-69 callers pass catalogue entry and edited file paths, none ending in '/', so nothing observable differs; drift (the severity already recorded).",["V14"])
set_('directory of a relative path',{"differences":[
 {"input":"\"a/b/\" (latent: no product path ends with '/')","answers":["relpath::dir_of -> \"a\"","catalogue::dir_of, files::dirname, desired/tools.rs inline -> \"a/b\"","config::parent -> \"a/b\""]},
 {"input":"\"\"","answers":["dir_of -> \"\"","config::parent -> None"]}]},
 "ver/g01 refuted F73 defect: the third difference ('two answers inside one run for a path with a trailing /') restates it, and no caller of crates/forge-check/src/catalogue.rs:67 dir_of passes a path ending in '/'. The copy stays as drift.",["V14"])
# V15 F90
fix_f('change as pack code reads it','DUP','crates/forge-check/src/functions/mod.rs:77',{"severity":"drift",
 "input":"base of an unchanged file: None from Moments::base, its text from Call::before (latent: every caller asks base() of a changed path)"},
 "ver/g01 refuted F90 as a defect: crates/forge-check/src/functions/mod.rs:109-111 base() is called only at functions/tests.rs:250 (`change.changed`), locks.rs:151 (`change.existing`) and locks.rs:156 (only when `m.changed(&lock_path)`), so no engine function asks base() of an unchanged path: drift, not defect.",["V15"])
# V16 F106
fix_f('lexical normal form of a path','DUP','crates/forge-core/src/relpath.rs:50',{"severity":"drift"},
 "ver/g01 refuted F106 as a defect: crates/forge-tools/src/served.rs:35 `normal(&cwd.join(f))` only gives normal() absolute paths, where popping at '/' is what normalize_lexically does too; the function-level copy is drift, no input shows a defect.",["V16"])
set_('lexical normal form of a path',{"differences":[
 {"input":"\"../a\" (latent: served::normal is only given cwd.join(f), an absolute path)","answers":["normalize_lexically -> \"../a\"","served::normal -> \"a\""]},
 {"input":"a root that is not normalised","answers":["in_repo (served.rs) does not normalise the root","relative_to does"]}]},
 "ver/g01 refuted F106: served.rs:35 `normal(&cwd.join(f))` and :144 are the only uses, so the '../a' difference is latent; the duplicate \"'../a'\" row is merged and its second answer kept as its own input.",["V16"])
