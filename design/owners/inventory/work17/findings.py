import json
INV = '/private/tmp/claude-503/s/086674814698/scratchpad/inv'
T = 'crates/forge-tests/src/'
H = 'crates/forge-core/src/world/home.rs'
F = []
def f(code, family, concept, at, others, what, evidence, severity, input=''):
    F.append({'code': code, 'family': family, 'concept': concept, 'at': at, 'others': others, 'what': what,
              'evidence': evidence, 'severity': severity, 'input': input})

f('DUP', 'tests', 'pack test cases as trials', T + 'pack_test.rs:30',
  ['crates/forge-tools/src/audit.rs:74', 'crates/forge-app/src/pack/rules.rs:55', 'crates/forge-packs/src/load/items/rule.rs:216'],
  'CASE_KEYS copies the case kinds of `pack test` but lacks `fails` (Expect::Fails, 06.73). names() lists no trial for a rule\'s fails cases, and outcome() is never asked about them, so a failing fails case never fails `cargo t`.',
  'const CASE_KEYS: &[&str] = &["match", "no_match"];  vs  enum Expect { Match, NoMatch, Fails }  /  matching.chain(not).chain(fails)',
  'defect', 'bundled packs/python/pytest/rules/run.yaml has tests.fails[0]; `pack test --json` prints {"item":"python/pytest/run","expect":"fails","case":0,...}; no trial `python/pytest/run::fails[0]` exists, so outcome "fail" there is never reported')
f('DUP', 'tests', 'pack test cases as trials', T + 'pack_test.rs:62',
  ['crates/forge-packs/src/model/items.rs:1033', 'crates/forge-app/src/pack/catalogue.rs:36'],
  'names() counts cases as value.tests.match / value.tests.no_match; a catalogue\'s `tests` is a list (Vec<CatalogueCase>), so tests["match"] is Null and every catalogue case is missing from the trials. pack test runs and prints them as expect "match".',
  'let count = item["value"]["tests"][*key].as_array().map_or(0, Vec::len);  vs  pub tests: Vec<CatalogueCase>',
  'defect', 'packs/python/catalogues/helpers.yaml `tests: [- files: ...]`: pack test prints {"item":"python/helpers","expect":"match","case":0}; names() lists no python/helpers trial, so a failing catalogue case passes `cargo t`')
f('DOC', 'tests', 'pack test cases as trials', 'crates/forge-tests/tests/packs/main.rs:1',
  ['crates/forge-app/src/pack/test.rs:46'],
  'The packs binary says it has one trial per case of "every loaded rule, policy and capability"; pack test runs rules, policies and catalogues (capabilities have no cases), and with the two defects above it actually covers rule match/no_match and policy cases only.',
  '//! One trial per test case of every loaded rule, policy and capability (spec 02.64–02.69)',
  'smell')
f('DUP', 'tool-resolution-provision', 'asset key of this machine in a tool pin', T + 'npm.rs:29',
  [T + 'uv.rs:17', 'crates/forge-tools/src/provision.rs:45'],
  'The harness asset key has no libc: product platform_keys tries `<os>-<arch>-musl` first on musl Linux. pinned_bun then downloads the glibc Bun on a musl machine while Forge would use the musl one.',
  'format!("{os}-{arch}")  vs  Libc::Musl => vec![format!("{base}-musl"), base]',
  'defect', 'cargo t on Alpine x86_64 with no Forge-cached Bun: harness unpacks bun-linux-x64-baseline.zip (glibc), which does not run; install_npm_tools fails; Forge picks Linux-x86_64-musl')
f('DUP', 'tool-resolution-provision', 'asset key of this machine in a tool pin', T + 'uv.rs:17', [T + 'npm.rs:29'],
  'Two identical copies of the asset key (one with match, one with if).', 'let os = if std::env::consts::OS == "macos" { "Darwin" } else { "Linux" };', 'drift')
f('DUP', 'tool-resolution-provision', 'executable of a pinned bundled tool', T + 'npm.rs:86',
  [T + 'uv.rs:28', T + 'fixtures.rs:220', 'crates/forge-tests/tests/forge/s05_norms_capabilities_setups/setups.rs:49'],
  'Four ways to get a pinned tool\'s executable: pinned_bun and pinned_uv (Forge\'s shared copy, else a harness download), installed_pin (read-only cache, then shared, else install through forge check), and setups.rs uv_exe (installed_pin for uv, a second path to the same uv as pinned_uv). pinned_bun/pinned_uv never look in FORGE_TEST_TOOL_CACHE.',
  'let forge_copy = paths::shared_cache_root().join("tools/bun")...  vs  paths::readonly_tool_cache().into_iter().chain([paths::shared_cache_root()])',
  'drift', 'CI with FORGE_TEST_TOOL_CACHE holding uv and bun and an empty shared cache: pinned_uv/pinned_bun download again although installed_pin would find them')
f('DUP', 'tool-resolution-provision', 'pinned release unpacked into a directory once', T + 'npm.rs:67',
  [T + 'uv.rs:54', T + 'http.rs:224', T + 'pack_test.rs:183', 'crates/forge-core/src/archive.rs:55'],
  'Download, sha check, unpack and rename-into-place written twice (npm, uv); the tmp-then-rename pattern appears again in upstream and pack_test::ensure.',
  'let tmp = dir.with_extension(format!("tmp-{}", std::process::id())); ... if fs::rename(&tmp, dir).is_err()', 'smell')
f('DUP', 'tool-resolution-provision', 'release pin of a bundled tool', T + 'npm.rs:42', [T + 'uv.rs:31'],
  'npm reads the pin into a Pin struct; pinned_uv reads the same provision fields inline with its own `text` closure.',
  'let text = |v: &serde_json::Value| v.as_str().expect("uv\'s provision field is a string").to_owned();', 'smell')
f('DUP', 'tool-resolution-provision', 'uv settings of the shared cache', T + 'uv.rs:72',
  [T + 'uv.rs:115', T + 'uv.rs:132', T + 'uv.rs:139', T + 'pack_test.rs:167'],
  'UV_PYTHON_INSTALL_DIR / UV_CACHE_DIR / UV_PYTHON_PREFERENCE built five times. tool_bin and python312 use a raw Command (developer\'s full environment inherited) while Project::uv runs in the sandbox env.',
  '.env("UV_PYTHON_INSTALL_DIR", shared.join("uv-python")).env("UV_CACHE_DIR", shared.join("harness/uv-cache"))',
  'drift', 'a developer with UV_NO_CACHE=1 or UV_OFFLINE=1 exported: tool_bin/python312 obey it, Project::uv does not')
f('DUP', 'hooks-session', 'hook event of a Forge hook wrapper command', T + 'fixtures.rs:467',
  [T + 'session.rs:455', 'crates/forge-app/src/host/hooks.rs:122'],
  'Two parsers of the product wrapper (hooks.rs wrapper) give different answers: hook_event_of needs "exec claude-forge hook " and keeps the whole rest; forge_hook_of needs only "claude-forge hook " and keeps the first word.',
  'command.rfind("exec claude-forge hook ")  ...  Some((false, rest.to_string()))  vs  command.rfind("claude-forge hook ") ... rest.split_whitespace().next()',
  'drift', 'command `sh -c \'... exec claude-forge hook pre-tool --x\'`: forge_entries says hook_event "pre-tool --x", dispatch runs "pre-tool"; command `claude-forge hook stop` (no exec): dispatch runs it, forge_entries ignores it')
f('DUP', 'hooks-session', 'command line as the agent\'s Bash runs it', T + 'session.rs:421', [T + 'session.rs:392'],
  'bash_through ("carried through as Claude Code would") runs `/bin/sh -c <cmd>` without sourcing CLAUDE_ENV_FILE and without CLAUDE_PROJECT_DIR/CLAUDE_ENV_FILE; agent_bash sources the env file SessionStart wrote. Two answers to how the agent\'s Bash runs a command.',
  'self.project.program("/bin/sh").args(["-c", command]).from_agent().run()  vs  .arg(format!(". \\"$CLAUDE_ENV_FILE\\"; {line}"))',
  'drift', 'session_start exports PATH to a venv; bash_through("python -c 1") runs the system python while agent_bash runs the venv\'s')
f('DUP', 'other', 'pseudo-terminal size', T + 'terminal.rs:49', [T + 'terminal.rs:121'],
  'The 50 x 200 terminal is written in start() and restated in screen() as NonZeroU16::MIN + 49 / + 199; nothing ties them.',
  'PtySize { rows: 50, cols: 200, ... }  vs  (std::num::NonZeroU16::MIN.saturating_add(49), std::num::NonZeroU16::MIN.saturating_add(199))',
  'drift')
f('DUP', 'other', 'exit code of an ended process', T + 'terminal.rs:215', [T + 'run.rs:173'],
  'Run.code is 128 + signal for a signal death (run_command, Running); Terminal::finish takes portable_pty\'s exit_code, which reports a signal death differently, so `Run::exit(130)` means different things by how the run was started.',
  'i32::try_from(status.exit_code()).unwrap_or(i32::MAX)  vs  status.code().unwrap_or_else(|| 128 + status.signal().unwrap_or(0))',
  'drift', 'a terminal run killed by SIGINT: not 130, unlike the same command via spawn()+finish()')
f('DUP', 'paths-files', 'every file below a directory', T + 'files.rs:23', [T + 'files.rs:51', T + 'fixtures.rs:202'],
  'Three recursive walks. files_below and find_named follow symlinked directories (Path::is_dir); walk() records a link as "-> target". A symlink loop recurses until the stack overflows in the first two.',
  'if path.is_dir() { out.extend(files_below(&path)); }  vs  let Ok(meta) = fs::symlink_metadata(&path)',
  'drift', 'dir with `loop -> .`: files_below(dir) never returns; tree(dir) records "loop" as "-> ."')
f('DUP', 'tool-resolution-provision', 'first executable named X on a PATH', T + 'gg.rs:17',
  [T + 'paths.rs:227', 'crates/forge-tests/tests/forge/s10_apply/entries.rs:292', 'crates/forge-app/src/exec.rs:112', 'crates/forge-tools/src/resolve.rs:436'],
  'Three harness lookups on a PATH (base_path, process PATH, machine_path) beside the product ones; the harness ones accept any regular file, the product requires the executable bit.',
  '.map(|dir| dir.join("git")).find(|p| p.is_file())  vs  std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)',
  'drift', 'a non-executable file `git` earlier on PATH: git_exe returns it, Forge skips it')
f('DUP', 'tool-resolution-provision', 'version of a tool from its --version text', T + 'gg.rs:36',
  ['crates/forge-tools/src/versions.rs:150', 'crates/forge-app/src/apply/ask.rs:23'],
  'git_version re-implements versions::version_in with the same regex to predict what Forge reads; product itself has a second variant (first_version needs x.y.z).',
  'regex::Regex::new(r"(\\d+)\\.(\\d+)(?:\\.(\\d+))?")', 'drift')
f('DUP', 'notes-text-output', 'terminal escape sequences removed', T + 'terminal.rs:258', ['crates/forge-tools/src/output.rs:8'],
  'The harness\' ANSI stripper differs from Forge\'s in the CSI parameter class: it lacks ":" (0x3A), so colon-separated SGR sequences stay in the transcript.',
  r'\x1b\[[0-9;?<=>]*[ -/]*[@-~]  vs  \x1b\[[0-?]*[ -/]*[@-~]',
  'drift', '"\\x1b[38:5:196mX": product strips to "X", Terminal::output keeps the escape')
f('DUP', 'servers', 'one Content-Length framed message read', T + 'lsp.rs:44',
  ['crates/forge-services/src/rpc.rs:23', 'crates/forge-services/src/rpc.rs:50'],
  'The test LSP client reads frames differently from Forge: header name is case-sensitive, a blank line before any header ends the headers, and a non-JSON body ends the whole stream (product reads it as null).',
  'line.strip_prefix("Content-Length:")  vs  k.eq_ignore_ascii_case("content-length")',
  'drift', 'a frame "content-length: 2\\r\\n\\r\\n{}": product reads {}, the harness reads a 0-byte body, fails JSON, and its reader thread stops: every later request panics "no answer"')
f('ERR', 'servers', 'LSP request answered within a wait', T + 'lsp.rs:88', [],
  'A server-to-client request (has id and method) is neither returned, kept in notices, nor answered; a server waiting on it blocks and the test sees a timeout.',
  'if msg.get("id") == Some(&json!(id)) && msg.get("method").is_none() { return msg; } if msg.get("id").is_none() { self.notices.push(msg); }',
  'smell')
f('DEAD', 'servers', 'notifications an LSP client read', T + 'lsp.rs:20', [],
  'pub field `notices` is filled and never read by any test.', 'pub notices: Vec<Value>,', 'smell')
f('DEAD', 'test-harness', 'harness helpers with no caller', T + 'terminal.rs:180',
  [T + 'terminal.rs:174', T + 'terminal.rs:187', T + 'terminal.rs:200', T + 'process.rs:203', T + 'state.rs:127', T + 'pack.rs:38'],
  'No caller in src or tests: Terminal::answer, answer_each, interrupt (and send_line, used only by them), Running::interrupt, Project::assert_refused, Pack::id.',
  'pub fn answer(&mut self, prompt: &str, reply: &str) -> &mut Self', 'smell')
f('DEAD', 'test-harness', 'non-unix fallbacks', T + 'paths.rs:166', [T + 'project.rs:499', T + 'run.rs:179'],
  '#[cfg(not(unix))] variants in a crate that uses std::os::unix unconditionally (release.rs, fixtures.rs, npm.rs, serve.rs): they can never compile into a build.',
  '#[cfg(not(unix))] fn same_file(_: &fs::File, path: &Path) -> bool { path.exists() }', 'smell')
f('DOC', 'test-harness', 'path of the binary under test', T + 'paths.rs:7', [T + 'paths.rs:65'],
  'The module table gives FORGE_BIN\'s default as <target>/debug/claude-forge; the code uses <target>/forge-test/claude-forge.',
  '//! | `FORGE_BIN` | `<target>/debug/claude-forge` |  vs  None => target_dir().join(BUILD_PROFILE).join("claude-forge")',
  'defect', 'a person reading the table builds `cargo build -p forge-cli` and gets "the binary under test is missing"')
f('DOC', 'test-harness', 'JSON lines parsed', T + 'run.rs:418', [],
  'Doc promises "JSON lines, or one JSON array, as values"; the code parses line by line only.',
  '/// JSON lines, or one JSON array, as values.  ... text.lines().filter(..).map(|l| serde_json::from_str(l)..)',
  'defect', 'stdout "[\\n {\\"a\\":1}\\n]" gives Err("not a JSON line"); stdout "[{\\"a\\":1}]" gives one array value, not its item')
f('DOC', 'test-harness', 'bounded wait for a condition', T + 'process.rs:63', [T + 'lsp.rs:86', T + 'serve.rs:77', T + 'terminal.rs:156'],
  '"The one wait of the harness" while Lsp::request, ask_socket and Terminal::press wait with their own timeouts and sleeps.',
  '/// Checks `f` every 20 ms for at most `wait`; whether it ever held. The one wait of the harness.', 'smell')
f('ERR', 'test-harness', 'upstream file fetched once into the shared cache', T + 'http.rs:236', [],
  'Every 4xx from upstream is kept as `status` forever, though the doc reasons about "a package that does not exist"; a rate limit (403/429) poisons the shared cache for every later run.',
  'if (400..500).contains(&code) { let _ = fs::write(dir.join("status"), code.to_string()); return Err(code); }',
  'defect', 'GitHub answers 429 once for the uv release asset: <shared cache>/mirror/github.com/.../status = 429; every later test needing uv fails with HTTP 429 until the cache is wiped')
f('DUP', 'test-harness', 'PATH of the sandbox', T + 'fixtures.rs:236', [T + 'project.rs:171', T + 'pack_test.rs:164'],
  'PATH composed three times; on_path sets it from scratch, so a second on_path (or an earlier p.env("PATH")) loses the first directory.',
  'p.env("PATH", &format!("{}:{}:{}", bin.display(), p.sandbox_bin().display(), paths::base_path()));',
  'defect', 'on_path(&p, "a", "x", t1); on_path(&p, "b", "y", t2): PATH = b:bin:base, x is no longer found (no current test does this)')
f('DUP', 'state-cache', 'config root of the sandbox', T + 'state.rs:77', [T + 'project.rs:78', H + ':116'],
  'config/forge is written in Project::without_git (mirror config) and again in config_root.',
  'crate::http::write_mirror_config(&physical.join("config/forge"), ...)  vs  self.sandbox().join("config/forge")', 'drift')
f('DUP', 'state-cache', 'command with a cold cache', T + 'state.rs:101', [T + 'session.rs:76'],
  'private_cache + env_remove("FORGE_TOOL_CACHE") written for commands and again for sessions.',
  'self.private_cache(); self.forge_cmd().args(args).env_remove("FORGE_TOOL_CACHE")', 'drift')
f('DUP', 'state-cache', 'old test leftovers pruned by age', T + 'pack_test.rs:199', [T + 'paths.rs:186'],
  'Two loops removing directory entries older than an age (KEEP_OLD, TEST_PROJECT_DAYS).',
  'let age = old.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());', 'smell')
f('DUP', 'state-cache', 'repo id of a repository root', T + 'state.rs:16', [H + ':28', H + ':33', 'crates/forge-services/src/socket.rs:22'],
  'The harness computes the repo id itself (by design, "never asked of Forge"); it hashes display() (lossy) and falls back to the unresolved path where the product errors.',
  'sha256_hex(physical.display().to_string())[..16]  vs  Sha256::digest(path.as_os_str().as_encoded_bytes()); hex(&digest[..8])',
  'drift')
f('DUP', 'servers', 'type service socket of the repository', T + 'state.rs:83', [H + ':212', 'crates/forge-services/src/socket.rs:22'],
  'The long-path fallback returns any forge-<16 hex>.sock in TMPDIR instead of the hash of this repository\'s socket path, which socket::address decides.',
  'find(|path| ... re.is_match(n))  vs  tmpdir.join(format!("forge-{}.sock", hex(&digest[..8])))',
  'drift', 'cache path long enough for the 103-byte fallback and a second server (LSP hub) also falling back in the same TMPDIR: types_socket may return the hub\'s socket')
f('DUP', 'state-cache', 'state and cache paths restated', T + 'state.rs:30',
  [H + ':229', H + ':249', H + ':264', H + ':269', H + ':279', H + ':289', H + ':88', H + ':222', 'crates/forge-check/src/run.rs:205'],
  'repo_state, machine_record, session_store, user_session_store, capability_log_path, facts_dir, selector_dir, release::cached_release, clear_old_runs (test-projects) restate Home\'s layout; rule_state restates forge-check\'s own path (a product-side second owner outside Home).',
  'self.repo_state().join("rules").join(rule)  vs  rules_state: self.repo_state.join("rules")', 'drift')
f('DR9', 'apply-writing', 'entries of a record file', T + 'record.rs:14', ['crates/forge-apply/src/record.rs:406', 'crates/forge-launcher/src/pin.rs:64'],
  'A second reader of the record format (line based); only \\" is unescaped. pin_version_at replaces the first "forge = " line anywhere, the launcher requires it as the first key.',
  'out[i].1.insert(k.trim().to_string(), v.replace("\\\\\\"", "\\""));', 'drift',
  'a record value "a\\\\b" reads as a\\\\b (doubled), the product reads a\\b')
f('DR9', 'capabilities', 'field of the shipped selector configuration', T + 'selector.rs:34', ['crates/forge-capabilities/src/config.rs:78'],
  'A second reader of selector.yaml (top-level line match) that reads a product crate\'s source file directly instead of going through the binary (forge-tests: only the binary and the hook protocol).',
  'line.strip_prefix(&format!("{field}:")).map(|v| v.trim().trim_matches(\'"\')...)', 'drift',
  '`model: some-model  # pinned` gives "some-model  # pinned"')
f('DR9', 'capabilities', 'decision lines of the capability log', T + 'selector.rs:242', ['crates/forge-capabilities/src/log.rs:97', 'crates/forge-capabilities/src/log.rs:44'],
  'Second reader of the capability log line format; agrees today.', '[_, session, "decision", id, values, outcome] =>', 'smell')
f('DUP', 'packs-loading-model', 'grep rule fixture with match and no_match cases', T + 'gg.rs:133', [T + 'fixtures.rs:87', T + 'gg.rs:167'],
  'gg::grep_rule builds the same item as fixtures::grep_rule_at with fixed arguments (description, **/*.txt, a.txt), differing only in the no_match text; file_case\'s shape is inlined in grep_rule_at.',
  '"tests": {"match": [file_case("a.txt", ...)], "no_match": [file_case("a.txt", "fine\\n")]}  vs  "no_match": [{"files": {path: "nothing to see\\n"}}]',
  'smell')
f('DUP', 'packs-loading-model', 'committed applied project', T + 'fixtures.rs:343', [T + 'fixtures.rs:368', T + 'selector.rs:209'],
  'The commit init / apply / commit apply sequence written three times.', 'p.commit("init"); p.apply(); p.commit("apply");', 'smell')
f('DUP', 'packs-loading-model', 'texts restated from their fixtures', T + 'fixtures.rs:260', [T + 'fixtures.rs:251', T + 'fixtures.rs:272', T + 'fixtures.rs:286', T + 'fixtures.rs:173', T + 'gg.rs:174'],
  'TODO_MSG, NOTE_MSG and SHIPIT_REASON copy text out of TODO_RULE, NOTE_RULE and SHIPIT_DENY; RULE ("t/no-todo") restates gg_project\'s separate "t" and "no-todo".',
  'pub const TODO_MSG: &str = "No TODO left in code.";  vs  description: No TODO left in code.', 'drift')
f('DUP', 'packs-loading-model', 'policy fixture denying rm', T + 'fixtures.rs:319', [T + 'fixtures.rs:112'],
  'Two rm-deny policy fixtures (deny_policy: -r flags; no_rm_policy: any rm).', '"guards": [{"decision": "deny", "command": {"name": ["rm"]}...', 'smell')
f('LIT', 'test-harness', 'cargo profile of the binary under test', T + 'bin/forge-t.rs:42', [T + 'paths.rs:59', T + 'paths.rs:77'],
  'The profile name is written in forge-t and in forge_bin\'s message although paths::BUILD_PROFILE owns it.',
  'step(&["build", "--profile", "forge-test", "-p", "forge-cli", "--bin", "claude-forge"])', 'drift')
f('LIT', 'test-harness', 'harness timeouts', T + 'serve.rs:68', [T + 'lsp.rs:103', T + 'selector.rs:186', T + 'terminal.rs:156', T + 'process.rs:100', T + 'serve.rs:77'],
  'Bare durations: 10 s stop, 120 s initialize, 3000 ms selector timeout, 40 ms key pause, 2 s drain; ask_socket reuses START_SECS (a start wait) as a per-answer read timeout.',
  'if self.running.exited_within(Duration::from_secs(10))', 'smell')
f('LIT', 'hooks-session', 'wake exit code', T + 'session.rs:662', ['crates/forge-app/src/host/wire.rs:45'],
  'Exit 2 restated (WAKE_EXIT); fine for an assertion of the protocol, noted for completeness.', 'if self.run.code != 2', 'smell')
f('NAME', 'hooks-session', 'assertion a Stop block', T + 'session.rs:635', ['crates/forge-app/src/host/wire.rs:276'],
  'blocks() is has_context(): a Stop block and plain added context render identically, so the name promises a distinction the assertion cannot make.',
  'pub fn blocks(&self, text: &str) -> &Self { self.has_context(text) }', 'smell')
f('NAME', 'test-harness', 'command of a project', T + 'run.rs:24', [T + 'project.rs:420'],
  'The command builder is named Forge but runs any program (git, tar, uv, sh, bun).', 'pub struct Forge<\'p> { project: &\'p Project, program: PathBuf, ...', 'smell')
f('NAME', 'test-harness', 'content of a file a test writes', T + 'yaml.rs:7', [T + 'pack.rs:68', T + 'project.rs:202'],
  'Doc ("one YAML document") is the content type of every pack file, templates included, and dedents/trims it; Project::file writes the same text as is. Two answers to how a test file\'s text is written.',
  'pub fn file(mut self, rel: &str, doc: impl Into<Doc>)  vs  pub fn file(&self, rel: &str, content: &str)',
  'drift', 'Pack::file("setups/s/t.py", "  x = 1\\n") writes "x = 1\\n"; Project::file writes "  x = 1\\n"')
f('NAME', 'packs-loading-model', 'project items written into .forge/', T + 'project.rs:254', [T + 'pack.rs:148'],
  'A nameless Pack::new("") is used as a bag of project items.', 'self.items(Pack::new("").rule(rel, doc))', 'smell')
f('ERR', 'tests', 'pack test results written once per build', T + 'pack_test.rs:155', [T + 'pack_test.rs:185', T + 'pack_test.rs:97'],
  'A lock that cannot be created or taken is dropped (runs unlocked), a tmp dir that cannot be made returns silently, an unreadable run.json becomes Null: every trial then fails with "printed no line ... (exit null)" instead of the cause.',
  'let _lock = lock_file().filter(|lock| lock.lock().is_ok()); ... if fs::create_dir_all(&tmp).is_err() { return; }', 'smell')
f('ERR', 'packs-loading-model', 'pack norm appended whole', T + 'pack.rs:61', [],
  'A norm is silently not added when `norms` was set to a non-array with field().', 'if let Value::Array(list) = norms { list.push(norm); }', 'smell')
f('ERR', 'paths-files', 'snapshot of a directory tree', T + 'files.rs:70', [T + 'files.rs:67'],
  'An unreadable file becomes empty bytes and an unreadable link "-> ", so snapshot comparisons can pass while reads failed.', 'out.insert(rel, fs::read(&path).unwrap_or_default());', 'smell')
f('ERR', 'hooks-session', 'SessionStart hook', T + 'session.rs:170', [],
  'The env file is created with its error ignored.', 'let _ = std::fs::write(self.project.env_file(), "");', 'smell')
f('VIS', 'test-harness', 'pub harness items used only inside the harness', T + 'process.rs:148',
  [T + 'process.rs:153', T + 'process.rs:158', T + 'process.rs:174', T + 'process.rs:209', T + 'process.rs:241', T + 'terminal.rs:74', T + 'session.rs:297', T + 'state.rs:55', T + 'state.rs:119', T + 'selector.rs:46', T + 'selector.rs:166', T + 'paths.rs:59', T + 'paths.rs:234', T + 'selector.rs:26', T + 'serve.rs:17', T + 'terminal.rs:18', T + 'process.rs:15'],
  'pub items with no use from the test binaries: Running::pid/stdout/stderr/wait_for/terminate/kill, Terminal::output, Session::hooks_at_once, capability_log_path, load_errors, shipped_config_path, Selector::requests, BUILD_PROFILE, PASSED_THROUGH, DUMMY_KEY, START_SECS, EXPECT_SECS, FINISH_SECS.',
  'pub fn pid(&self) -> u32', 'smell')
f('DR4', 'test-harness', 'booleans for meaning in the harness', T + 'session.rs:30',
  [T + 'fixtures.rs:423', T + 'selector.rs:269', T + 'project.rs:45', T + 'release.rs:36'],
  'user_level: bool, Entry.user: bool, Decision.selected: bool, private_cache: Cell<bool>, release_dir(good_sums: bool).', 'user_level: bool,', 'smell')
f('DUP', 'notes-text-output', 'notes of a kind', T + 'report.rs:10', [T + 'state.rs:190', T + 'run.rs:353', T + 'project.rs:480'],
  'Notes filtered by kind in four helpers over two sources (a run\'s report, status --json).', '.filter(|n| n["kind"] == kind)', 'smell')
f('DUP', 'test-harness', 'command run that must succeed', T + 'npm.rs:56', [T + 'uv.rs:122', T + 'uv.rs:145', T + 'run.rs:212'],
  'Run-and-assert written three more times with raw Command beside Forge::run().success().',
  'assert!(out.status.success(), "{cmd:?} failed: {}", String::from_utf8_lossy(&out.stderr));', 'smell')
f('DUP', 'test-harness', 'wait for a text in the terminal', T + 'terminal.rs:98', [T + 'terminal.rs:130'],
  'expect and expect_screen repeat the poll / gone / panic loop.', 'gone = !self.running() && self.readers.iter().all(JoinHandle::is_finished);', 'smell')
f('DUP', 'test-harness', 'request header', T + 'http.rs:148', [T + 'http.rs:40'],
  'Request.user_agent stores the User-Agent a second time (lowercased) beside headers.', 'if name == "user-agent" { request.user_agent = value.to_ascii_lowercase(); }', 'smell')
f('DUP', 'tool-resolution-provision', 'PyPI index of the mirror', T + 'uv.rs:153', [T + 'http.rs:183'],
  'pypi_mirror rebuilds the UV_DEFAULT_INDEX value of package_mirrors.', 'format!("{}/pypi.org/simple", crate::http::mirror_url())', 'smell')
f('DUP', 'test-harness', 'commit of the project', T + 'project.rs:370', [T + 'project.rs:365'],
  'git commit argument list written twice.', 'self.git(["commit", "-q", "--allow-empty", "--no-verify", "-m", message]);', 'smell')
f('SIZE', 'tests', 'pack test results written once per build', T + 'pack_test.rs:151', [],
  'ensure (46 code lines) locks, configures the sandbox, runs, validates lines, writes, renames and prunes old builds.', 'fn ensure(dir: &Path) {', 'smell')
f('DUP', 'test-harness', 'whether nextest arguments select the packs binary', T + 'bin/forge-t.rs:17', [],
  'Recognises only `--test packs`, `--test=packs` and `binary(packs)`; another filterset naming the binary gets `--test forge` added and selects nothing.',
  'args.windows(2).any(|w| w[0] == "--test" && w[1] == "packs") || args.iter().any(|a| a == "--test=packs" || a.contains("binary(packs)"))',
  'smell', 'cargo t -E \'binary_id(forge-tests::packs)\' runs zero tests')
f('DUP', 'test-harness', 'target directory', T + 'paths.rs:35', [],
  'A relative CARGO_TARGET_DIR is joined to the workspace root; cargo resolves it from the working directory.',
  'if let Some(dir) = non_empty("CARGO_TARGET_DIR") { return workspace_root().join(dir); }', 'smell',
  'CARGO_TARGET_DIR=t cargo t run from crates/forge-tests: cargo builds into crates/forge-tests/t, the harness looks in <ws>/t')
f('ERR', 'test-harness', 'loopback server of the files below a directory', T + 'http.rs:101', [T + 'http.rs:208'],
  'files() joins the request path without the ".." check upstream() has.', 'fs::read(root.join(r.path.trim_start_matches(\'/\')))', 'smell')

open(INV + '/p1/h17.findings.jsonl', 'w').write('\n'.join(json.dumps(x) for x in F) + '\n')
print(len(F))
