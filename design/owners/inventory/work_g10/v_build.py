import json
V=[]
def v(claim,verdict,evidence,why): V.append(dict(claim=claim,verdict=verdict,evidence=evidence,why=why))
# defects
v("F0 DUP defect pack_test.rs:30 CASE_KEYS lacks `fails`: rule fails cases never become trials","confirmed",
 "crates/forge-tests/src/pack_test.rs:30 `const CASE_KEYS: &[&str] = &[\"match\", \"no_match\"];` vs crates/forge-app/src/pack/rules.rs:55 `matching.chain(not).chain(fails)`; packs/python/pytest/rules/run.yaml:13 `fails:`",
 "names() only counts tests.match/no_match from the dump's raw YAML value; pack test runs and prints expect 'fails' (Expect strum snake_case). No reconciliation of printed lines against listed trials, so a failing fails case is silent.")
v("F1 DUP defect pack_test.rs:62 catalogue `tests` is a list, so catalogue cases are missing from the trials","confirmed",
 "pack_test.rs:62 `item[\"value\"][\"tests\"][*key].as_array()`; packs/python/catalogues/helpers.yaml `tests:\\n  - files:`; crates/forge-app/src/pack/catalogue.rs:56 `CaseLine { ..., expect: Expect::Match, ...}`",
 "dump's value is the parsed file (pack/mod.rs file_json); a list indexed by \"match\" is Null, so zero trials while pack test prints python/helpers::match[0].")
v("F5 DOC defect paths.rs:7 module table says FORGE_BIN default <target>/debug/claude-forge","confirmed",
 "crates/forge-tests/src/paths.rs:7 `| FORGE_BIN | <target>/debug/claude-forge |` vs paths.rs:65 `target_dir().join(BUILD_PROFILE).join(\"claude-forge\")` with BUILD_PROFILE=\"forge-test\"",
 "Doc contradicts code. Severity is closer to drift/smell (a misleading doc; the error message at paths.rs:74 names the right build command).")
v("F6 DOC defect run.rs:418 parse_json_lines promises 'or one JSON array'","confirmed",
 "crates/forge-tests/src/run.rs:418 `/// JSON lines, or one JSON array, as values.` then `text.lines().filter(..).map(|l| serde_json::from_str(l)...)`",
 "A pretty-printed array errors per line; a one-line array yields one Array value, not its items.")
v("F8 ERR defect http.rs:236 any 4xx (incl. 429/403) cached forever as `status`","confirmed",
 "crates/forge-tests/src/http.rs:236 `if (400..500).contains(&code) { let _ = fs::write(dir.join(\"status\"), code.to_string()); return Err(code); }` and http.rs:216 reads `status` before fetching",
 "The shared cache persists across runs (target/forge-test-cache); a transient 429/403 is replayed until wiped.")
v("F9 DUP defect fixtures.rs:236 on_path sets PATH from scratch","confirmed",
 "crates/forge-tests/src/fixtures.rs:236 `p.env(\"PATH\", &format!(\"{}:{}:{}\", bin.display(), p.sandbox_bin().display(), paths::base_path()));`",
 "Mechanism confirmed, but latent: every caller (resolution.rs:123,150,178,197,224; setups.rs:44) calls on_path once per project, so no current test observes it; severity should be drift.")
v("F30 NAME defect refusals.rs:203 s02_16_a pins 02.14","confirmed",
 "crates/forge-cli/tests/refusals.rs:203 `fn s02_16_a_packs_atom_naming_the_pack_itself_or_its_subtree_is_refused()`; spec/02-packs.md:51 02.14 '...or a pack naming itself or a pack of its own subtree, is rejected'; activation.rs:174 `// naming itself or its own subtree: crates/forge-cli/tests/refusals.rs`; activation.rs:178 s02_16_status...",
 "Filtering on s02_14_ misses it; s02_16 filter runs an unrelated behaviour.")
v("F98 DUP defect policies.rs:17 guard()/decider_policy() hard-code tests whatever command/decider","confirmed",
 "crates/forge-tests/tests/forge/s04_rules/policies.rs:21 `\"tests\": {\"match\": [\"deploy prod\"], \"no_match\": [\"true\"]}` used by guards.rs:53 for `{\"name\": [\"prisma\"], \"sub\": [\"migrate\", \"reset\"]}`; policies.rs:39 `\"npx cowsay\"` for decider package-add (guards.rs:202)",
 "The fixture packs carry false match cases; only observable when `forge pack test` is run on them (no test does), so it is a fixture contract violation more than an observed failure. Same pattern in crates/forge-guard/tests/guard.rs:123 (placeholder tests patched in).")
v("F137 DUP defect steps.rs:527 pid file read differently; s08_38_b/s08_68 pass vacuously on an empty pid file","refuted",
 "steps.rs:538 action `echo $$ > {w} && mv {w} {s} && exec sleep 300`; steps.rs:544 `running.wait_for_file(&started, 120)`; process.rs:189 wait_for_file panics when the file never appears",
 "The DUP (4 copies, 3 with unwrap_or_default) is real, but the stated input cannot happen: `started` only appears through `mv` after echo succeeded, so it always holds the pid when wait_for_file returns; if echo fails the file never appears and wait_for_file fails the test. The unwrap_or_default is an ERR smell, not a defect.")
v("F230 DUP defect npm.rs:29 harness asset key has no libc; musl Linux gets glibc Bun","confirmed",
 "crates/forge-tests/src/npm.rs:29-39 `format!(\"{os}-{arch}\")` vs crates/forge-tools/src/provision.rs:45 `Libc::Musl => vec![format!(\"{base}-musl\"), base]`; packs/typescript/bun/tools/bun.yaml:96-97 has Linux-x86_64 and Linux-x86_64-musl",
 "On Alpine with no Forge-cached Bun, the harness unpacks the glibc baseline zip. Same in uv.rs:17.")
v("F236 DUP defect fixtures.rs:467 hook_event_of vs session.rs:455 forge_hook_of disagree","confirmed",
 "fixtures.rs:467 `command.rfind(\"exec claude-forge hook \")` ... `Some((false, rest.to_string()))` vs session.rs:455 `command.rfind(\"claude-forge hook \")` ... `rest.split_whitespace().next()`; product writer crates/forge-app/src/host/hooks.rs:136 always `exec {PROGRAM} {call}`",
 "Two parsers, different answers for 'claude-forge hook stop' (no exec) and 'exec claude-forge hook pre-tool x'. Neither input is written by Forge today, so severity is drift rather than defect.")
v("F250 DUP defect state.rs:16 harness repo id hashes display() and falls back to the unresolved path","confirmed",
 "crates/forge-tests/src/state.rs:17-18 `root.canonicalize().unwrap_or_else(|_| root.to_path_buf()); sha256_hex(physical.display().to_string())[..16]` vs crates/forge-core/src/world/home.rs:33 `Sha256::digest(path.as_os_str().as_encoded_bytes())` and home.rs:28 `root.canonicalize()?`",
 "Non-UTF-8 root bytes give U+FFFD in display(): different id. Reachable only with FORGE_TEST_TMPDIR under a non-UTF-8 dir.")
v("F272 ERR defect steps.rs:572 empty pid file parses to 0; s08_38_b/s08_68/s06_126_d pass vacuously","refuted",
 "steps.rs:572/594 and servers.rs:255 read `started` only after wait_for_file(&started,120); the action creates `started` by `mv` after `echo $$` succeeded",
 "Same as F137: unreachable input; keep as ERR smell (unwrap_or_default on a value that is always present).")
# drifts
v("F10 LIT drift forge-t.rs:42 profile literal beside paths::BUILD_PROFILE","confirmed","crates/forge-tests/src/bin/forge-t.rs:42 `step(&[\"build\", \"--profile\", \"forge-test\", ...` vs paths.rs:59 `pub const BUILD_PROFILE: &str = \"forge-test\";` and paths.rs:76 message","Three spellings of one profile name.")
v("F13 NAME drift yaml.rs:7 Doc is used for every pack file and dedents","confirmed","crates/forge-tests/src/pack.rs:68 `pub fn file(mut self, rel: &str, doc: impl Into<Doc>)`; yaml.rs:16 `Doc(dedent(text))` vs project.rs:202 `pub fn file(&self, rel: &str, content: &str)` writes as is","Pack::file('setups/s/t.py','  x = 1\\n') writes 'x = 1\\n' (dedent) while Project::file keeps it; 'one YAML document' misnames non-YAML files.")
v("F26 INV8 drift forge-ecosystems python/mod.rs:228 cfg(test) module never runs","confirmed","crates/forge-ecosystems/src/python/mod.rs:228 `#[cfg(test)] mod tests`; crates/forge-ecosystems/Cargo.toml `[lib] test = false`","Dead test code in a library crate.")
v("F28 INV8 drift forge-model tests/conditions.rs + rstest dev-dep","confirmed","crates/forge-model/tests/conditions.rs exists; crates/forge-model/Cargo.toml `[dev-dependencies] rstest.workspace = true`; ARCHITECTURE.md:73 INV8","Library crate test target.")
for n,a,b in [(31,"refusals.rs:107 assert_refused_at","state.rs:140"),(32,"refusals.rs:94 assert_refused","state.rs:127"),(33,"refusals.rs:121 assert_refused_saying","state.rs:154")]:
    v(f"F{n} DUP drift {a} verbatim copy of Project","confirmed",f"crates/forge-cli/tests/refusals.rs vs crates/forge-tests/src/{b}: identical find/panic bodies","Bodies byte-identical apart from the issue source.")
v("F34 DUP drift refusals.rs:78 load failure decided by Catalog::load Err vs pack validate exit 1","confirmed","refusals.rs:80 `assert!(failed && !issues.is_empty(), \"the packs load\")` vs state.rs:120 `run.exit(1); run.load_issues()`","Two definitions of 'the load failed'.")
v("F35 DUP drift refusals.rs:17 REGISTRY re-composes forge-cli code.rs registry()","confirmed","refusals.rs:17-23 vs crates/forge-cli/src/code.rs:7-14: same four lines","code.rs registry is pub(crate) so the test copies it; nothing ties them.")
v("F36 DUP drift refusals.rs:57 Load::issues re-implements pack validate (Trusted vs Full, no severity)","confirmed","refusals.rs:61 `bundled_checks: BundledChecks::Trusted` vs crates/forge-packs/src/source.rs:178 with_project `BundledChecks::Full`; refusals.rs:70 json without severity vs crates/forge-app/src/pack/mod.rs:42 with severity","A refusal raised only under Full checks of bundled packs is missed by Load::issues.")
v("F38 DUP drift refusals.rs:45 Load::items via files() includes children, write_items does not","confirmed","refusals.rs:46 `items.files().into_iter().skip(1)...` vs crates/forge-tests/src/pack.rs:148 write_items iterates self.files only; pack.rs:141 files() recurses children","Latent: items() is only called with child-less Pack::new(\"\").")
v("F39-F50 DUP drift refusals.rs helpers copied verbatim from the behaviour suite (sampled 39, 43, 49, 50)","confirmed","refusals.rs:234 replacing == s02_packs/items.rs:8; refusals.rs:795 files_rule == files_run.rs:9; refusals.rs:1300-1307 TODO/ranged == versions.rs:14-22; refusals.rs:911 SED_FIX == fix_tests.rs:20","Byte-identical bodies.")
v("F55 INV8 drift library crates carry tests/ targets","confirmed","crates/forge-core/tests/core.rs, crates/forge-guard/tests/guard.rs, crates/forge-model/tests/conditions.rs, crates/forge-packs/tests/schemas.rs; ARCHITECTURE.md:73","INV8 and the layout disagree.")
v("F57 DUP drift guard.rs:149 bundled_commands second reader of commands/*.yaml","confirmed","crates/forge-guard/tests/guard.rs:149-171 walk + `forge_core::yaml::parse_strict` + `serde_json::from_value` over ../../packs","Bypasses Catalog::load and FileTree::bundled.")
v("F59 DUP drift three in-memory catalog loads disagree on bundled tree/checks","confirmed","guard.rs:134 `bundled: FileTree::empty(), ... BundledChecks::Full`; conditions.rs:68 same; refusals.rs:59 `FileTree::bundled()`, `BundledChecks::Trusted`","Note: conditions.rs uses FileTree::empty, not bundled (multi #52 says refusals/conditions use bundled: conditions.rs does not).")
v("F67 DOC drift main.rs:34 MAP lists forge-hooks and layers for launcher/tests","confirmed","crates/forge-tests/tests/forge/main.rs:48 `(\"forge-hooks\", 5)`, :36 `(\"forge-launcher\", 1)`, :51 `(\"forge-tests\", 7)`; ARCHITECTURE.md:56-58 `| — | forge-launcher` / `| — | forge-tests`; crates/ has no forge-hooks","")
v("F70 DUP drift managers.rs:47 path_with drops the sandbox bin","confirmed","s03_conditions/managers.rs:47 `format!(\"{}:{}\", bin.display(), forge_tests::paths::base_path())` vs project.rs:171 `format!(\"{}:{}\", self.sandbox_bin().display(), paths::base_path())`","")
v("F73 DUP drift s10_apply.rs:63 key_path splits the TOML array on ','","confirmed","crates/forge-tests/tests/forge/s10_apply.rs:65-66 `inner.split(',').map(|s| s.trim().trim_matches('\"'))`","path = [\"a,b\", \"c\"] gives a.b.c.")
v("F129/F232 DUP drift four ways to get a pinned tool executable; pinned_uv/pinned_bun ignore FORGE_TEST_TOOL_CACHE","confirmed","crates/forge-tests/src/uv.rs:34 `paths::shared_cache_root().join(\"tools/uv\")` only; fixtures.rs:221 `paths::readonly_tool_cache().into_iter().chain([paths::shared_cache_root()])`","")
v("F133/F271 INV8/DUP drift s04_96..s04_115 tested in forge-guard tests and the behaviour suite under the same names","confirmed","crates/forge-guard/tests/guard.rs:251 `fn s04_99_the_guard_follows_what_runs` and crates/forge-tests/tests/forge/s04_rules/policies/guards.rs:42 same name","")
v("F134 DOC drift s06_tools.rs:21 lists 06.123/126/133/137 as untested","unsure","crates/forge-tests/tests/forge/s06_tools.rs:21 list vs servers.rs tests s06_124/126/133/137","Not re-read line by line; servers.rs does define s06_126_c/d, s06_133_a, s06_137 (seen at servers.rs:233,262,579,606).")
v("F148/F183/F237 DUP drift agent Bash run four ways; only agent_bash sources CLAUDE_ENV_FILE and sets CLAUDE_PROJECT_DIR","confirmed","crates/forge-tests/src/session.rs:421 bash_through `self.project.program(\"/bin/sh\").args([\"-c\", command]).from_agent().run()` vs session.rs:392 agent_bash sourcing the env file","")
v("F158 DUP drift versions.rs:22 TODO/FIXME consts copy gg()/gg2() templates","confirmed","versions.rs:22 `const TODO: &[&str] = &[\"grep\", \"--no-index\", \"-n\", \"-e\", \"TODO\", \"--\", \"{files}\"];` (also refusals.rs:1300)","")
v("F184 DUP drift post_tool.rs:270 wake() decides a wake as exit 2 by hand","confirmed","s09_session/post_tool.rs:270 `let woke = r.run.code == 2;` vs session.rs:661 wakes `self.run.code != 2 || !self.run.stderr.contains(text)`","")
v("F231 DUP drift uv.rs:17/npm.rs:29 two identical asset_key copies","confirmed","crates/forge-tests/src/uv.rs:17-25 and npm.rs:29-39","Same mapping, one with if, one with match.")
v("F235 DUP drift uv.rs UV_* env built five times; tool_bin/python312 inherit the developer environment","confirmed","uv.rs:113 `let mut cmd = Command::new(pinned_uv());` with .env(UV_*) and no env_clear; uv.rs:79 Project::uv uses program() (sandbox env)","A developer UV_INDEX_URL or UV_PYTHON_PREFERENCE leaks into tool_bin/python312.")
v("F238 DUP drift terminal.rs 50x200 in start() and screen()","confirmed","terminal.rs:49 `PtySize { rows: 50, cols: 200, ...}` vs terminal.rs:121 `NonZeroU16::MIN.saturating_add(49) ... (199)`","")
v("F239 DUP drift Terminal::finish exit code vs exit_code 128+signal","confirmed","terminal.rs:215 `i32::try_from(status.exit_code()).unwrap_or(i32::MAX)` vs run.rs:173 `status.code().unwrap_or_else(|| 128 + status.signal().unwrap_or(0))`","")
v("F240 DUP drift three recursive walks; files_below/find_named follow symlinked dirs","confirmed","files.rs:28 `if path.is_dir() { out.extend(files_below(&path)); }` vs files.rs:62 `fs::symlink_metadata(&path)`","")
v("F241 DUP drift harness PATH lookups accept any regular file, product needs exec bit","confirmed","paths.rs:229 `.find(|p| p.is_file())` vs crates/forge-app/src/exec.rs:120 `.find(|p| is_executable(p))`","")
v("F243 DUP drift harness ANSI regex lacks ':' in CSI params","confirmed","terminal.rs:262 `\\x1b\\[[0-9;?<=>]*[ -/]*[@-~]` vs crates/forge-tools/src/output.rs:13 `\\x1b\\[[0-?]*[ -/]*[@-~]`","ESC[38:5:1m stays in the harness transcript.")
v("F244 DUP drift lsp.rs:44 frame reader differs from product (case, blank line, non-JSON)","confirmed","crates/forge-tests/src/lsp.rs:53-56 `if line.is_empty() { break; } if let Some(v) = line.strip_prefix(\"Content-Length:\")` and :61 `serde_json::from_slice(&body).ok()` vs crates/forge-services/src/rpc.rs:31-39,47","All three differences hold.")
v("F251 DUP drift types_socket long-path fallback returns any forge-<16hex>.sock","confirmed","state.rs:88-95 `.find(|path| ... re.is_match(n))` vs crates/forge-services/src/socket.rs:22-27 hash of this path","")
v("F253 DR9 drift record.rs second record reader; pin_version_at replaces the first forge = line anywhere","confirmed","crates/forge-tests/src/record.rs:56-60 `if !done && line.trim_start().starts_with(\"forge = \")` vs crates/forge-launcher/src/pin.rs:93-101 read_pin returns on the first non-comment line","")
v("F254 DR9 drift selector.rs:34 shipped() reads the product config file by line","confirmed","crates/forge-tests/src/selector.rs:38-40 `line.strip_prefix(&format!(\"{field}:\")).map(|v| v.trim().trim_matches('\"')...)`","'model: x # comment' yields 'x # comment'.")
v("F268 DUP drift policies.rs:62 OS oracle from std::env::consts::OS","confirmed","s04_rules/policies.rs:63 `let here = std::env::consts::OS;` vs crates/forge-app/src/pipeline.rs:108-112 this_os `_ => Os::Linux`","Differs only on unsupported OSes (freebsd).")
# multi differences
v("M3 exit code of an ended process: Terminal::finish vs exit_code","confirmed","terminal.rs:215 vs run.rs:173","Same as F239.")
v("M6 terminal escape sequences removed: ':' difference and CR normalisation","confirmed","terminal.rs:262-265 `.replace(\"\\r\\n\", \"\\n\").replace('\\r', \"\")` vs output.rs:8-19 (no CR handling)","Same question: text with escapes removed.")
v("M7 Content-Length framed message: three differences","confirmed","lsp.rs:44-62 vs rpc.rs:23-48","")
v("M8 ask_socket uses START_SECS as per-answer read timeout","confirmed","crates/forge-tests/src/serve.rs:77 `stream.set_read_timeout(Some(Duration::from_secs(START_SECS)))`","")
v("M9 difference: 'unreadable entry: ... files_below panics'","refuted","files.rs:23-35 files_below never reads file contents and drops read_dir errors (`if let Ok(entries)` / `.flatten()`)","files_below cannot panic on an unreadable entry; the symlink-following difference in the same concept is confirmed.")
v("M10 JSON of a project file: json_file Null vs read_json panic on absent","confirmed","policies.rs:54-58 `if !p.exists(rel) { return Value::Null; }` vs fixtures.rs:390 read_json panics","")
v("M12 'text of a project file, empty when absent' owned by Project::read","refuted","project.rs:222-224 `fs::read_to_string(self.path(rel)).unwrap_or_else(|e| panic!(...))`","Project::read answers 'text of a file that must exist' (panics on absence); it is not the owner of 'empty when absent'. file_or_empty and the inline unwrap_or_default copies are copies of each other; the owner row is wrong.")
v("M13 mtimes reads every file's bytes to list keys","confirmed","files.rs:76-84 `tree(dir, skip).into_keys()` and tree reads `fs::read(&path)`","")
v("M17 type service socket: three differences","confirmed","state.rs:83-95, servers.rs:138-149 `n.starts_with(\"forge-\")`, servers.rs:114 literal 103 vs socket.rs SUN_PATH_MAX","")
v("M19 clear_old_runs skips locked runs; pack_test prune skips only .lock and current dir","confirmed","paths.rs:180-185 try_lock; pack_test.rs:199-204","")
v("M20 user level settings ignore CLAUDE_CONFIG_DIR","confirmed","project.rs:113 `self.home().join(\".claude\")` vs crates/forge-core/src/world/env.rs:170 `absolute_path(\"CLAUDE_CONFIG_DIR\").or_else(...)`","Agrees today (sandbox never sets it).")
v("M22 asset key on musl","confirmed","see F230","")
v("M26 first file named X on a PATH: is_file vs executable","confirmed","see F241","")
v("M34 capability_status searches deep with find_id","confirmed","s05_norms_capabilities_setups/capabilities.rs:70-73 `find_id(&report[\"capabilities\"], id)`","")
v("M36 audits_after_apply doc promises the audits section as text, returns whole status","confirmed","s06_tools/audit.rs:22-26 `/// The audits section of forge status --json, as text` ... `p.status_json()`","DOC smell.")
v("M38 hook event of a wrapper command: two differences","confirmed","see F236","")
v("M41 wake re-decided as code==2","confirmed","see F184","")
v("M50 Load::issues vs validate: Trusted, no severity","confirmed","see F36","")
v("M51 REGISTRY copy","confirmed","see F35","")
v("M52 difference 'refusals/conditions FileTree::bundled'","refuted","crates/forge-model/tests/conditions.rs:68 `bundled: FileTree::empty()`","conditions.rs uses an empty bundled tree like guard.rs; only refusals.rs uses FileTree::bundled(). The DUP itself stands.")
v("M53 NoCode builtins differ (guard returns forge_guard builtins, conditions none)","confirmed","guard.rs:37 builtins via forge_guard::builtins(); conditions.rs:25 Vec::new() (per ledger evidence; guard.rs:30-50 read)","")
v("M57 pack test cases as trials: fails and catalogue missing","confirmed","see F0, F1","")
v("M59 cargo profile of the binary under test","confirmed","see F5, F10","")
v("M70 policy item: guard()/decider_policy() hard-coded tests","confirmed","see F98","")
v("M83 selector timeout 500 ms vs 3000 ms","confirmed","capabilities.rs:49 `write_selector_config(p, endpoint, KEY_VARIABLE, 500)` vs selector.rs:186 `..., 3000)`","")
v("M84 shipped selector config: trailing comment kept","confirmed","see F254","")
v("M87 forge block markers: unmarked drops any '# forge:' line, product keeps it","unsure","s10_apply.rs:48 `text.lines().filter(|l| !l.contains(\"# forge:\"))` vs crates/forge-apply/src/edit/block.rs:35 `l.trim() == BEGIN`","Different questions: unmarked is an oracle that strips marker lines from a file for comparison; block::find locates the block. The stated difference is real for a user line containing '# forge:' but they are not the same function; a loose copy at best.")
v("M88 record entries: key_path splits on ','","confirmed","see F73","")
v("M89 pin_version_at vs launcher first key","confirmed","see F253","")
v("M96 background pid: s08_38_b/s08_68/s06_126_d pass vacuously on an empty pid file","refuted","see F137/F272","The empty-file input is unreachable (atomic mv + wait_for_file).")
v("M99 OS name oracle","confirmed","see F268","")
v("M101 crate layer map","confirmed","see F67","")
v("M105 Pack::file dedents, Project::file does not","confirmed","yaml.rs:35-47 dedent; pack.rs:68; project.rs:202","")
v("M107 refusal test numbered under another spec item","confirmed","see F30","")
v("M117 s06_28 asserts the same uncovered note as s06_36","unsure","resolution.rs:293 and versions.rs:59 per ledger evidence","Not re-read in full.")
# smells sample
v("S3 DEAD terminal.rs answer/answer_each/interrupt, Project::assert_refused have no caller","confirmed","grep: `.answer(` only in terminal.rs:25 doc example; answer_each only in README.md:164; Project::assert_refused callers are all Load::assert_refused in refusals.rs","")
v("S24 ERR http.rs:101 files() joins the request path without the '..' check","confirmed","http.rs:101 `fs::read(root.join(r.path.trim_start_matches('/')))` vs http.rs:209 `if rest.split('/').any(|s| s == \"..\")`","")
v("S51 DUP refusals.rs drop_field defined three times","confirmed","refusals.rs:712, 914, 968","")
v("S66 DUP schemas.rs walk","confirmed","crates/forge-packs/tests/schemas.rs:8-18","")
v("S72 ERR s05_norms_capabilities_setups.rs:23 read failures become empty","confirmed","s05_norms_capabilities_setups.rs:23-30 `fs::read_dir(&dir).map(...)...unwrap_or_default()`","")
v("S81 DUP environments.rs:14 RULE repeats fixtures::RULE","confirmed","s03_conditions/environments.rs:14 and fixtures.rs:173 `\"t/no-todo\"`","")
v("S84 LIT s11_33 hook event list hand copy","confirmed","s11_outputs_cli.rs:608 literal list vs crates/forge-app/src/hook/event.rs enum (PostToolTypes, BatchEnd, Permission, SubagentStart, ...)","")
v("S99 DUP policies.rs json_file vs read_json","confirmed","see M10","")
v("S117 DR7 selector_notes filter on text 'selector'","confirmed","capabilities.rs:76-78","")
v("S123 ERR catalogues.rs:313 any non-zero validate exit passes","confirmed","s05_norms_capabilities_setups/catalogues.rs:315 `assert_ne!(run.code, 0, ...)`","")
v("S15 VIS pub items unused by test binaries (sample: BUILD_PROFILE)","unsure","paths.rs:59 pub const BUILD_PROFILE used only in paths.rs","Plausible; not every listed item grepped.")
v("S12 NAME run.rs:24 builder named Forge runs any program","confirmed","uv.rs:79 `self.program(pinned_uv())` returns Forge<'_>","")
missed=[
 "crates/forge-tests/src/pack_test.rs:93 outcome()/ensure(): lines that `pack test --json` prints for a case with no listed trial are stored and never reported, and the run's exit code is never a trial; this unreconciled gap is what makes F0 (fails cases) and F1 (catalogue cases) silent. One trial (or a check in ensure) comparing printed line names to names() would catch any future case kind (drift, test-harness).",
 "crates/forge-tests/src/http.rs:207-213 upstream(): the mirror cache key is the URL only (`<shared cache>/mirror/<rest>/body`) while the doc says the Accept header is passed to 'index servers that answer by it'; the first Accept wins for every later client (e.g. PyPI simple JSON vs HTML, npm abbreviated vs full metadata), so a client asking another format gets the cached one (drift, test-harness).",
 "crates/forge-packs/tests/schemas.rs:37-43: the test deletes and rewrites the committed `schemas/` directory of the checkout when it differs (remove_dir_all on the source tree), a test with side effects on the repository; and the file layout `<name>.schema.json` with pretty JSON + newline is decided only in this test (smell, tests).",
 "crates/forge-app/src/pack/mod.rs:67 pack::schemas() has no caller (forge-cli has no `pack schemas` command) yet crates/forge-app/src/lib.rs:15 lists it; the only consumer of forge_packs::schemas() writing files is the library test above (dead, outside these families, noted while checking).",
 "crates/forge-guard/tests/guard.rs:123: Acme::guard patches placeholder tests {match: ['deploy prod']} into every policy lacking tests, the same false-case pattern as F98, in the forge-guard test binary (drift, tests).",
 "crates/forge-tests/src/uv.rs:129 python312(): unlike tool_bin it does not set UV_PYTHON_PREFERENCE=only-managed for the find, and runs a raw Command with the developer's environment, so a developer's UV_PYTHON_PREFERENCE/UV_PYTHON changes which interpreter the test gets (drift, test-harness).",
]
json.dump({"verdicts":V,"missed":missed},open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/ver/g10-tests.json','w'),indent=1)
from collections import Counter
print(len(V),Counter(x['verdict'] for x in V),len(missed))
