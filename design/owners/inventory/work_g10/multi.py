T = "crates/forge-tests/tests/forge/"
H = "crates/forge-tests/src/"
R = "crates/forge-cli/tests/refusals.rs"
G = "crates/forge-guard/tests/guard.rs"
C = "crates/forge-model/tests/conditions.rs"
HARN = "forge-tests harness (crates/forge-tests/src)"

def m(concept, owner_now, owner_should, impls, diffs, enforce):
    return dict(concept=concept, owner_now=owner_now, owner_should=owner_should,
                implementations=impls, differences=diffs, enforce=enforce)

CI = "CI pattern check in scripts/ci/architecture.py over crates/*/tests and crates/forge-tests/tests"
M = []
# ---------------------------------------------------------------- harness: environment and processes
M.append(m("PATH of a sandbox process",
 H+"project.rs:170 Project::base_env", HARN+": Project::base_env plus one Project::prepend_path(dir) that composes onto the current PATH",
 [H+"project.rs:170 owner Project::base_env (sandbox_bin:base_path)",
  H+"fixtures.rs:231 copy on_path (bin:sandbox_bin:base_path, set from scratch)",
  H+"pack_test.rs:164 copy ensure (sandbox_bin:machine_path)",
  T+"s03_conditions/managers.rs:47 copy path_with (bin:base_path, no sandbox bin)",
  T+"s06_tools/resolution.rs:463 copy inline PATH of s06_151_d",
  T+"s06_tools/resolution.rs:484 copy inline PATH of s06_151_e"],
 ["on_path(&p,'a','x',t1); on_path(&p,'b','y',t2) -> PATH=b:<sandbox bin>:<base>; x is no longer found (each call rebuilds PATH from scratch instead of prepending)",
  "p.env(\"PATH\", &path_with(bin)) in s03_68_b/c -> PATH=<bin>:<base>; claude-forge and forge (sandbox bin) are no longer on PATH for any later run; base_env and on_path keep them",
  "pack_test::ensure -> PATH uses paths::machine_path() (the developer's PATH), every other composer uses paths::base_path()"],
 "Make Project::env private for PATH (a typed Project::prepend_path is the only door); "+CI+": no `\"PATH\"` string literal outside crates/forge-tests/src/project.rs"))
M.append(m("process run that must succeed",
 H+"run.rs:212 Run::success", HARN+": Forge::run().success() (Project::program for any program)",
 [H+"run.rs:212 owner Run::success", H+"npm.rs:56 copy run (raw Command + assert)", H+"uv.rs:107 copy tool_bin inline Command + assert", H+"uv.rs:129 copy python312 inline Command + assert"],
 ["uv::tool_bin / python312 use std::process::Command: the developer's whole environment is inherited; Project::uv / Run::success run with the sandbox env only (env_clear + base_env)",
  "failure output: Run::success panics with the whole run shown (command, code, stdout, stderr); npm::run shows only its own message"],
 "Route every harness process through run::Forge; "+CI+": no `Command::new` outside crates/forge-tests/src/run.rs, process.rs, terminal.rs"))
M.append(m("uv environment of a harness uv run",
 H+"uv.rs:72 Project::uv", HARN+": one fn uv_env() used by Project::uv, tool_bin, python312, pack_test::ensure",
 [H+"uv.rs:72 owner Project::uv", H+"uv.rs:107 copy tool_bin", H+"uv.rs:129 copy python312 (twice)", H+"pack_test.rs:167 copy ensure (UV_PYTHON_INSTALL_DIR)"],
 ["tool_bin/python312: raw Command, so UV_* variables are added over the developer's environment (a developer UV_INDEX_URL leaks in); Project::uv: sandbox env only"],
 "One private fn uv_env in uv.rs; "+CI+": no `UV_PYTHON_INSTALL_DIR` literal outside uv.rs"))
M.append(m("exit code of an ended process",
 H+"run.rs:173 exit_code", HARN+": run::exit_code, applied to the pty status too",
 [H+"run.rs:173 owner exit_code (128 + signal)", H+"run.rs:179 dead exit_code (non-unix)", H+"terminal.rs:207 copy Terminal::finish (portable_pty exit_code)"],
 ["process killed by SIGINT: run_command/Running give 130; Terminal::finish gives portable_pty's code (not 128+signal), so Run::exit(130) means different things by how the run was started"],
 "Terminal::finish converts through run::exit_code; delete the cfg(not(unix)) twin"))
M.append(m("bounded wait for a condition",
 H+"process.rs:64 poll", HARN+": process::poll (named wait constants in one policy table)",
 [H+"process.rs:64 owner poll", H+"files.rs:94 delegate wait_until", H+"process.rs:174 delegate Running::wait_for", H+"terminal.rs:98 copy Terminal::expect loop",
  H+"terminal.rs:130 copy Terminal::expect_screen loop", H+"lsp.rs:79 copy Lsp::request own timeout", H+"serve.rs:75 copy ask_socket read timeout",
  H+"terminal.rs:152 copy Terminal::press 40 ms sleep", H+"pack_test.rs:143 copy lock wait",
  T+"s06_tools/servers.rs:217 copy hand loop (200 ms sleep, bare 30 s)", T+"s06_tools/servers.rs:233 copy hand loop"],
 ["expect and expect_screen duplicate the poll/gone/panic loop", "s06_126_b/d sleep 200 ms against a bare 30 s; poll uses its own interval", "ask_socket uses START_SECS (a start wait) as per-answer read timeout"],
 "One wait (process::poll) with the waits named in one harness table; "+CI+": no `thread::sleep` in crates/forge-tests/tests"))
M.append(m("terminal size of a pty run",
 H+"terminal.rs:41 Terminal::start", HARN+": one const SIZE in terminal.rs",
 [H+"terminal.rs:41 owner Terminal::start (50x200 literal)", H+"terminal.rs:120 copy Terminal::screen (NonZeroU16::MIN+49 / +199)"],
 ["changing start() to 60x200 leaves screen() parsing 50 rows: the vt parser cuts the screen"],
 "One const (rows, cols) used by both"))
M.append(m("terminal escape sequences removed",
 "crates/forge-tools/src/output.rs:8 (product)", "product forge-tools output.rs (the harness keeps one oracle copy, documented as such)",
 ["crates/forge-tools/src/output.rs:8 owner (product)", H+"terminal.rs:258 copy clean"],
 ["CSI with ':' parameters (e.g. ESC[38:5:1m): product strips it ([0-?]), harness leaves it in the transcript ([0-9;?<=>])", "harness also normalises CR, product does not"],
 "Align the class to [0-?]; harness comment names output.rs as the oracle"))
M.append(m("Content-Length framed message",
 "crates/forge-services/src/rpc.rs:23 read_body / :55 write_frame", "product rpc.rs; test client keeps a black-box copy that follows the LSP base protocol",
 ["crates/forge-services/src/rpc.rs:23 owner read_body/read_frame", "crates/forge-services/src/rpc.rs:55 owner write_frame", H+"lsp.rs:44 copy read", H+"lsp.rs:65 copy Lsp::send"],
 ["header 'content-length: 5': product reads it (case-insensitive), lsp.rs read ignores it -> body len 0", "blank line before any header: product skips it, lsp.rs ends the headers -> reads 0 bytes",
  "non-JSON body: product gives Value::Null, lsp.rs returns None and ends the stream"],
 "Make the test client follow the same rules (case-insensitive name, skip leading blank lines); "+CI+": `Content-Length` literal only in rpc.rs and lsp.rs"))
M.append(m("JSON line exchange on a Unix socket",
 "crates/forge-services/src/socket.rs:105 (product)", "product socket.rs; harness serve::ask_socket is the test client",
 ["crates/forge-services/src/socket.rs:105 owner", H+"serve.rs:75 copy ask_socket"],
 ["ask_socket reads with START_SECS (a start wait) as the read timeout; product uses its policy answer wait"],
 "Name an ANSWER wait in the harness waits table"))
# ---------------------------------------------------------------- harness: files
M.append(m("every file below a directory",
 H+"files.rs:23 files_below", HARN+": files::files_below / files::tree (one walk, symlinks not followed)",
 [H+"files.rs:23 owner files_below", H+"files.rs:51 copy walk (tree snapshot)", H+"fixtures.rs:202 copy find_named", T+"s09_session/support.rs:133 copy walk in backdate_reviews",
  G.replace('guard.rs','guard.rs')+":150 copy walk (command model files)", "crates/forge-packs/tests/schemas.rs:8 copy walk", "crates/forge-packs/build.rs:71 owner (product build: bundled tree)"],
 ["a symlink to a directory: files_below/find_named follow it (Path::is_dir), walk records '-> target'; a link loop recurses until stack overflow in the first two",
  "unreadable entry: walk gives empty bytes, schemas.rs drops it, files_below panics"],
 "Expose one walk in forge_tests::files (lib.rs) and use it from every test crate; "+CI+": no `read_dir` in crates/*/tests outside crates/forge-tests/src/files.rs"))
M.append(m("JSON of a project file",
 H+"fixtures.rs:390 read_json", HARN+": fixtures::read_json/json_at",
 [H+"fixtures.rs:390 owner read_json", H+"fixtures.rs:384 delegate json_at", T+"s04_rules/policies.rs:54 copy json_file", T+"s10_apply.rs:57 delegate settings"],
 ["absent file: read_json panics, json_file returns Null"],
 "Delete json_file; one read_json with an explicit Option form if absence is a case"))
M.append(m("strings at a JSON path",
 H+"fixtures.rs:402 strings_at", HARN+": fixtures::strings_at",
 [H+"fixtures.rs:402 owner strings_at (dotted path)", T+"s04_rules/policies.rs:68 copy strings"],
 ["strings_at takes a dotted path, strings a Value; both give [] for a typo'd path or non-array, hiding the typo"],
 "Delete strings; strings_at panics on an absent path"))
M.append(m("text of a project file, empty when absent",
 H+"project.rs:222 Project::read (panics)", HARN+": Project::read_or_empty beside Project::read",
 [H+"project.rs:222 owner Project::read", T+"s07_decisions/file_and_decisions.rs:334 copy file_or_empty", "about 15 inline fs::read_to_string(..).unwrap_or_default() (env file, logs) in s06/s09/s12 tests"],
 ["unreadable file: Project::read panics, file_or_empty and inline copies give \"\" so the test passes vacuously"],
 CI+": no `read_to_string(` in crates/forge-tests/tests"))
M.append(m("snapshot of a directory tree",
 H+"files.rs:45 tree", HARN+": files::tree",
 [H+"files.rs:45 owner tree", H+"files.rs:76 delegate mtimes (reads every byte to list keys)", T+"s09_session/plan.rs:40 copy mtimes+age block", T+"s09_session/plan.rs:60 copy mtimes+age block"],
 ["unreadable file in tree: empty bytes, so two snapshots compare equal while reads failed"],
 "tree returns Result/panics on read errors; plan tests share one helper"))
M.append(m("sha256 hex of bytes",
 "crates/forge-core/src/hash.rs:11 (product)", "product forge-core hash (harness may not import forge_*: one harness copy, the oracle)",
 ["crates/forge-core/src/hash.rs:11 owner", H+"files.rs:12 copy sha256_hex", H+"files.rs:18 delegate file_sha256"],
 ["agree today (lowercase hex); file_sha256 reads the whole file, product streams"],
 "Keep one harness oracle; document it as the oracle of hash.rs"))
# ---------------------------------------------------------------- harness: Forge layout oracles
M.append(m("repo id of a repository root",
 "crates/forge-core/src/world/home.rs:28 RepoId::of_root", "product home.rs; harness state::repo_id is the one oracle (spec 12)",
 ["crates/forge-core/src/world/home.rs:28 owner RepoId::of_root", H+"state.rs:16 copy repo_id", H+"state.rs:25 delegate Project::repo_id", T+"s12_distribution/roots.rs:82 copy inline 16-hex shape check"],
 ["root whose canonicalize fails: product errors, harness hashes the unresolved path", "non-UTF-8 path: product hashes the encoded bytes, harness hashes display() (lossy U+FFFD) -> different id"],
 "Harness hashes as_os_str bytes and panics on canonicalize failure"))
M.append(m("Forge state and cache layout of a sandbox",
 "crates/forge-core/src/world/home.rs (Home: state_root, cache_root, repo_state, machine_record, session store, capability log, facts, selector, tool pin, launch dir, logs)",
 "product forge-core Home; harness state.rs is the single oracle module (one fn per spec-12 path), no test re-derives a path",
 [H+"state.rs:30 copy repo_state", H+"state.rs:35 copy machine_record", H+"state.rs:40 copy session_store", H+"state.rs:45 copy user_session_store",
  H+"state.rs:50 copy rule_state (product decides it in forge-check run.rs:205)", H+"state.rs:55 copy capability_log_path", H+"state.rs:65 copy facts_dir", H+"state.rs:70 copy selector_dir",
  H+"state.rs:77 copy config_root", H+"project.rs:64 copy Project::without_git (config/forge again)", H+"project.rs:119 copy state_root", H+"project.rs:124 copy cache_root",
  H+"paths.rs:107 copy shared_cache_root", H+"release.rs:64 copy cached_release", T+"s12_distribution/roots.rs:22 copy record_under",
  T+"s06_tools/provisioning.rs:12 copy pin_dir (+7 inline <cache>/tools/<tool>/<version>)", H+"fixtures.rs:220 copy installed_pin lookup path",
  T+"s06_tools/provisioning.rs:352 copy launched (<cache>/launch/<tool>)", T+"s09_session/start.rs:64 copy inline launch dir",
  T+"s06_tools/servers.rs:89 copy log location", T+"s06_tools/servers.rs:641 copy log location", T+"s06_tools/servers.rs:918 copy log location",
  T+"s06_tools/provisioning.rs:208 copy failures.json path", T+"s09_session/review.rs:272 copy verdicts.log path", T+"s12_distribution/install.rs:143 copy install.toml path",
  T+"s07_decisions/file_and_decisions.rs:44 copy notes dir", T+"s07_decisions/file_and_decisions.rs:215 copy notes dir"],
 ["record_under(state_root) re-writes <state>/<repo-id>/record.toml for another root instead of machine_record taking the root",
  "the server log is found three ways: any *.log under repo_state, files starting 'types' under state_root/repo_id, repo_state/types.log",
  "config/forge written by without_git and by config_root separately",
  "pin_dir and installed_pin both build <cache>/tools/<tool>/<version>; the lock name .{pin}.lock re-derived twice"],
 "All layout fns in harness state.rs taking the root; "+CI+": no `join(\"tools/`, `\"record.toml\"`, `\"launch\"`, `.log\"` literals in crates/forge-tests/tests"))
M.append(m("type service socket of a repository",
 "crates/forge-services/src/socket.rs:22 address", "product socket.rs; harness Project::types_socket the one oracle",
 ["crates/forge-services/src/socket.rs:22 owner address", H+"state.rs:83 copy Project::types_socket", H+"serve.rs:55 delegate Served::types_socket",
  T+"s06_tools/servers.rs:138 copy type_sockets", T+"s06_tools/servers.rs:127 copy regex in s06_124_b", T+"s06_tools/servers.rs:114 copy 103 limit"],
 ["long cache path: product uses TMPDIR/forge-<hash of this repo's socket path>.sock; types_socket returns ANY forge-<16hex>.sock in TMPDIR (another repo's socket matches)",
  "a file forge-old.sock in TMPDIR: type_sockets counts it (forge-*.sock), types_socket ignores it (regex)",
  "s06_124_a re-types 103 that forge-services names SUN_PATH_MAX"],
 "types_socket computes the hash; type_sockets delegates; "+CI+": no `forge-[0-9a-f]` regex in tests"))
M.append(m("cold cache of a sandbox run",
 H+"state.rs:101 Project::cold", HARN+": one fn applying private_cache + FORGE_TOOL_CACHE removal, used by Project::cold and Session::cold",
 [H+"state.rs:101 owner Project::cold", H+"session.rs:76 copy Session::cold"],
 ["agree today (private_cache + env_remove FORGE_TOOL_CACHE)"], "Session::cold delegates to the project"))
M.append(m("old test runs removed by age",
 H+"paths.rs:177 clear_old_runs", HARN+": one prune(dir, age) in paths.rs",
 [H+"paths.rs:177 owner clear_old_runs (TEST_PROJECT_DAYS)", H+"pack_test.rs:199 copy prune loop in ensure (KEEP_OLD)"],
 ["clear_old_runs skips locked runs; pack_test prune skips only the .lock name and the current dir"], "One prune fn"))
M.append(m("user level settings of the sandbox",
 "crates/forge-core/src/world/env.rs:170 (product, honours CLAUDE_CONFIG_DIR)", "product env.rs; one harness oracle Project::user_claude_dir",
 ["crates/forge-core/src/world/env.rs:170 owner", H+"project.rs:114 copy Project::user_claude_dir", H+"fixtures.rs:397 copy user_settings"],
 ["CLAUDE_CONFIG_DIR set: product uses it, harness always home/.claude (not set by the sandbox today)"], "user_settings delegates to user_claude_dir"))
M.append(m("machine docker configuration directory",
 "crates/forge-ecosystems/src/docker/socket.rs:40 (product)", "product; harness paths::machine_docker_config is test plumbing",
 ["crates/forge-ecosystems/src/docker/socket.rs:40 owner", H+"paths.rs:221 copy machine_docker_config"],
 ["harness uses DOCKER_CONFIG else $HOME/.docker of the developer; product derives from ports.var(HOME)"], "Document as plumbing; no shared code possible"))
# ---------------------------------------------------------------- harness: tools
M.append(m("asset key of this machine in a tool pin",
 "crates/forge-tools/src/provision.rs:45 platform_keys", "product provision.rs; one harness oracle (npm::asset_key) with the musl key",
 ["crates/forge-tools/src/provision.rs:45 owner platform_keys", "crates/forge-core/src/platform.rs:75 owner os_name/arch_name", H+"npm.rs:29 copy asset_key", H+"uv.rs:17 copy asset_key"],
 ["musl Linux x86_64: product picks Linux-x86_64-musl first, harness Linux-x86_64 (glibc Bun/uv) -> pinned_bun downloads a binary that does not run there"],
 "One harness fn in a shared module (pin.rs) returning the same ordered keys"))
M.append(m("release pin of a bundled tool",
 H+"npm.rs:42 pin", HARN+": one pin(tool) in a harness pin module",
 ["crates/forge-tools/src/provision.rs:507 owner (product)", H+"npm.rs:21 copy Pin", H+"npm.rs:42 copy pin", H+"uv.rs:31 copy inline in pinned_uv"],
 ["{version} template filled by hand in both; agree today"], "pinned_uv calls the shared pin()"))
M.append(m("pinned release unpacked into a directory once",
 "crates/forge-core/src/archive.rs:55 (product)", HARN+": one download(url, sha, dir, unpack) for npm and uv",
 ["crates/forge-core/src/archive.rs:55 owner (product)", H+"npm.rs:67 copy download (unzip)", H+"uv.rs:54 copy download (tar --strip-components=1)", H+"http.rs:224 copy tmp-then-rename", H+"pack_test.rs:183 copy tmp-then-rename"],
 ["unpack tool differs (unzip+move vs tar --strip); rename-into-place repeated 4 times"], "One harness download+install_whole fn"))
M.append(m("executable of a pinned tool",
 "none (four harness ways)", HARN+": fixtures::installed_pin (read-only cache, shared cache, else install through forge)",
 [H+"fixtures.rs:220 copy installed_pin", H+"npm.rs:86 copy pinned_bun", H+"uv.rs:28 copy pinned_uv", T+"s05_norms_capabilities_setups/setups.rs:49 copy uv_exe", T+"s06_tools/support.rs:79 delegate actionlint_exe"],
 ["only the read-only tool cache (FORGE_TEST_TOOL_CACHE) holds uv: uv_exe/installed_pin find it, pinned_uv downloads another copy into the shared cache",
  "pinned_bun/pinned_uv download with the harness's own downloader; installed_pin installs through Forge"],
 "pinned_uv/pinned_bun delegate to installed_pin; "+CI+": no `harness/uv-` paths"))
M.append(m("first file named X on a PATH",
 "crates/forge-tools/src/resolve.rs:436 (product)", HARN+": paths::find_on_path(path, name) requiring the executable bit",
 ["crates/forge-tools/src/resolve.rs:436 owner (product)", "crates/forge-app/src/exec.rs:112 copy (product)", H+"paths.rs:227 copy find_on_path (process PATH)", H+"gg.rs:17 copy git_exe (base_path)", T+"s10_apply/entries.rs:292 copy which (machine PATH)"],
 ["a non-executable regular file 'git' earlier on PATH: harness picks it (is_file), product skips it (executable bit)", "three PATHs searched: process PATH, base_path, machine_path"],
 "One harness fn taking the PATH; "+CI+": no `split(':')` over PATH in tests"))
M.append(m("version of a tool from its --version text",
 "crates/forge-tools/src/versions.rs:150 version_in", "product versions.rs; harness gg::git_version stays a literal oracle or asks Forge",
 ["crates/forge-tools/src/versions.rs:150 owner", "crates/forge-app/src/apply/ask.rs:23 copy (product, needs x.y.z)", H+"gg.rs:36 copy git_version"],
 ["agree today (same regex and padding)"], "Doc the oracle; drift guarded by s06 tests"))
M.append(m("PyPI index of the release mirror",
 H+"http.rs:179 package_mirrors", HARN+": http::package_mirrors exposes the index",
 [H+"http.rs:179 owner package_mirrors (UV_DEFAULT_INDEX)", H+"uv.rs:153 copy pypi_mirror"], ["agree today"], "pypi_mirror reads it from package_mirrors"))
M.append(m("platform triple of Forge's release archive",
 "crates/forge-core/src/platform.rs:65 forge_triple", "product; harness oracle",
 ["crates/forge-core/src/platform.rs:65 owner", H+"release.rs:14 copy triple"], ["agree (Linux always musl)"], "Document oracle"))
# ---------------------------------------------------------------- harness: reports and notes
M.append(m("notes of a kind in a report",
 H+"report.rs:10 note_texts", HARN+": report::note_texts over any report Value (run or status)",
 [H+"report.rs:10 owner note_texts", H+"state.rs:190 copy Project::take_notes_of", H+"run.rs:353 copy Run::has_note_with", H+"project.rs:480 copy Project::assert_note",
  T+"s04_rules/rules.rs:47 copy notes_text (no kind filter)", T+"s06_tools/reading.rs:54 copy inline (4 tests)", T+"s07_decisions/file_and_decisions.rs:198 copy inline status filter",
  T+"s05_norms_capabilities_setups/capabilities.rs:76 copy selector_notes (text contains 'selector')", T+"s06_tools/resolution.rs:338 copy inline note check"],
 ["notes_text returns notes of every kind joined; note_texts filters by kind", "selector_notes filters by text contains 'selector' (DR7): a reworded note makes s05_34/36/42 pass with a call made"],
 "Run and status report one Report type in the harness with notes_of(kind); "+CI+": no `[\"notes\"]` index in crates/forge-tests/tests"))
M.append(m("notes a hook recorded",
 H+"project.rs:472 take_notes (through forge status)", HARN+": Project::take_notes (black box)",
 [H+"project.rs:472 owner take_notes", T+"s07_decisions/file_and_decisions.rs:44 copy reads <state>/<repo>/notes on disk", T+"s07_decisions/file_and_decisions.rs:215 copy reads notes dir"],
 ["s07_3_b/s07_13_c read the store files on disk: a second reader of the notes format (DR9) and of internal state (forge-tests boundary)"],
 "Delete the disk readers"))
M.append(m("sorted paths of a rule's findings",
 H+"run.rs:385 Run::finding_paths", HARN+": Run::finding_paths / finding_messages (both sorted)",
 [H+"run.rs:385 owner finding_paths (sorted)", H+"run.rs:394 owner finding_messages (unsorted)", H+"report.rs:35 delegate finding_tuples",
  T+"s04_rules/rules/patterns.rs:30 copy sorted_messages", T+"s08_runs/change.rs:97 copy map .0", T+"s08_runs/change.rs:324 copy map .0+sort", T+"s08_runs/change.rs:341 copy",
  T+"s08_runs/change.rs:441 copy", T+"s08_runs/steps.rs:133 copy", T+"s07_decisions/personal_accept_settings.rs:341 copy", T+"s06_tools/servers.rs:404 copy",
  T+"s07_decisions/personal_accept_settings.rs:201 delegate messages"],
 ["finding_paths sorts, finding_messages does not: patterns.rs sorts locally and files_run/tool_keys sort inline three more times; three tests re-sort finding_paths"],
 "finding_messages sorts too; "+CI+": no `finding_tuples(` outside report.rs/run.rs"))
M.append(m("agent texts of a check run",
 "none", HARN+": Run::agent_texts",
 [T+"s11_outputs_cli.rs:66 copy finding_texts", T+"s04_rules/rules/tool_keys.rs:264 copy inline"], ["agree today"], "Add Run::agent_texts"))
M.append(m("entry of a report section by id",
 H+"report.rs:63 entry", HARN+": report::entry (exact) and report::find_id (deep) with distinct names",
 [H+"report.rs:63 owner entry", H+"report.rs:72 owner find_id (deep)", H+"fixtures.rs:156 delegate status_entry", T+"s05_norms_capabilities_setups/capabilities.rs:70 copy capability_status (find_id)",
  T+"s06_tools/audit.rs:31 copy eval_audit_is (by rule id)", T+"s04_rules/rules/tool_keys.rs:27 copy first_enforced", T+"s04_rules/rules/fix_tests.rs:124 copy inline enforcements[0]"],
 ["capability_status searches deep (find_id): an id nested anywhere matches; status_entry looks in the section only"],
 "status_entry(section, id) the only lookup"))
M.append(m("section of status as text",
 H+"report.rs:50 section_has", HARN+": report::section_has/section_lacks",
 [H+"report.rs:50 owner section_has", T+"s05_norms_capabilities_setups/setups.rs:29 copy setups_json", T+"s05_norms_capabilities_setups/setups.rs:722 copy inline", T+"s06_tools/versions.rs:344 copy inline"],
 ["agree today (to_string contains)"], "Delete setups_json"))
M.append(m("status json after apply",
 H+"project.rs:463 status_json", HARN+": Project::status_json",
 [H+"project.rs:463 owner status_json", T+"s06_tools/audit.rs:24 delegate audits_after_apply (doc says audits section as text)"],
 ["audits_after_apply returns the whole status Value, its doc promises the audits section as text"], "Fix doc or return the section"))
M.append(m("pack validation run and its output",
 H+"state.rs:113 Project::pack_validate / run.rs:379 Run::output", HARN+": pack_validate + assert_refused_*",
 [H+"state.rs:113 owner pack_validate", H+"run.rs:379 owner Run::output", T+"s05_norms_capabilities_setups/catalogues.rs:100 copy inline validate + format! join (7 joins in the suite)"],
 ["agree today"], CI+": no `\"validate\"` arg in crates/forge-tests/tests"))
# ---------------------------------------------------------------- harness: hooks and session
M.append(m("hook event of a Forge hook wrapper command",
 "crates/forge-app/src/host/hooks.rs:122 (product writer)", HARN+": one parser (fixtures::hook_event_of) used by forge_entries and Session::dispatch",
 ["crates/forge-app/src/host/hooks.rs:122 owner (writer)", H+"fixtures.rs:467 copy hook_event_of", H+"session.rs:455 copy forge_hook_of"],
 ["command \"sh -c '... claude-forge hook pre-tool --x'\" without 'exec ': forge_hook_of reads (false,'pre-tool'), hook_event_of reads nothing (entry dropped from forge_entries)",
  "command '... exec claude-forge hook pre-tool extra': hook_event_of gives 'pre-tool extra', forge_hook_of 'pre-tool'"],
 "Delete one; make the other pub(crate) in one module"))
M.append(m("Forge hook entries of a settings file",
 H+"fixtures.rs:437 forge_entries", HARN+": fixtures::forge_entries (Session::dispatch iterates it)",
 [H+"fixtures.rs:437 owner forge_entries", H+"session.rs:339 copy Session::dispatch settings walk", T+"s09_session/entries.rs:24 delegate rows", T+"s10_apply/entries.rs:196 copy hand walk of hook groups"],
 ["dispatch panics on non-JSON settings, forge_entries returns empty for a non-object hooks"], "dispatch built on forge_entries"))
M.append(m("command line as the agent's Bash runs it",
 H+"session.rs:392 Session::agent_bash", HARN+": Session::agent_bash (bash_through runs through it)",
 [H+"session.rs:392 owner agent_bash", H+"session.rs:421 copy bash_through", T+"s09_session/start.rs:211 copy in_shell", T+"s06_tools/provisioning.rs:459 copy inline s06_102_d", T+"s10_apply/entries.rs:261 copy run_without_forge (raw Command)", T+"s10_apply/tools.rs:246 copy raw Command"],
 ["bash_through: sh -c without sourcing CLAUDE_ENV_FILE and without CLAUDE_PROJECT_DIR; agent_bash sources it -> a PATH SessionStart exported is visible to agent_bash, not to bash_through",
  "in_shell and s06_102_d inline: no CLAUDE_PROJECT_DIR, trims stdout"],
 "bash_through calls agent_bash; "+CI+": no `\"sh\"`/`\"/bin/sh\"` program literal in crates/forge-tests/tests"))
M.append(m("whether a hook woke the agent",
 H+"session.rs:661 HookResponse::wakes", HARN+": HookResponse::wakes",
 [H+"session.rs:661 owner wakes (exit 2 restating WAKE_EXIT)", T+"s09_session/post_tool.rs:264 copy wake"], ["wake() re-decides 'woke' as code==2 without the stderr text"], "wake delegates"))
M.append(m("added context of a write cycle",
 H+"session.rs:437 contexts", HARN+": Cycle::contexts",
 [H+"session.rs:437 owner contexts", T+"s05_norms_capabilities_setups/norms.rs:36 copy contexts", T+"s05_norms_capabilities_setups/selection.rs:78 delegate post"], ["agree today"], "Add Cycle::contexts"))
M.append(m("tool call carried through the hooks",
 H+"session.rs:408 Session::write_through", HARN+": write_through plus a several-calls-one-batch form",
 [H+"session.rs:408 owner write_through", T+"s09_session/post_tool.rs:165 copy hand cycle", T+"s09_session/post_tool.rs:228 copy", T+"s09_session/post_tool.rs:364 copy",
  T+"s09_session/post_tool.rs:469 copy", T+"s09_session/pre_tool.rs:177 copy"], ["hand cycles skip PreToolUse's not_refused assertion"], "Add Session::writes_through(&[..])"))
M.append(m("started session",
 "none", HARN+": Project::started_session",
 [T+"s05_norms_capabilities_setups/selection.rs:51 copy started", "11 inline `p.session(); s.session_start(\"startup\")` in chapter 05"], ["agree"], "Harness helper"))
M.append(m("tool names of a hook matcher",
 "crates/forge-app/src/host/hooks.rs:113 (product)", HARN+": session::matcher_matches / one matcher_names",
 ["crates/forge-app/src/host/hooks.rs:113 owner", T+"s09_session/support.rs:57 copy matcher_names", T+"s09_session/entries.rs:128 copy inline split", H+"session.rs:445 copy matcher_matches"],
 ["matcher_names splits on '|', matcher_matches applies an anchored regex"], "One harness fn"))
M.append(m("FORGE_DEBUG log of a run",
 "none", HARN+": a Project::debug_log() reader of the 11.39 log (typed JSON lines)",
 [T+"s09_session/post_tool.rs:418 copy post_tool_cpu", T+"s06_tools/audit.rs:171 copy", T+"s06_tools/servers.rs:420 copy", T+"s06_tools/servers.rs:428 copy", T+"s06_tools/servers.rs:467 copy",
  T+"s06_tools/servers.rs:486 copy", T+"s08_runs/steps.rs:301 copy", T+"s08_runs/steps.rs:305 copy", T+"s06_tools/reading.rs:115 copy", T+"s11_outputs_cli.rs:688 copy"],
 ["tests grep raw text '\"ran\"' plus ruff argument fragments: they depend on argument order in the bundled ruff tool file"],
 CI+": `FORGE_DEBUG` only in crates/forge-tests/src"))
M.append(m("hook wrapper command of a hook event",
 "crates/forge-app/src/host/hooks.rs:122", "product; test expectation a literal (spec 10 Formats)",
 ["crates/forge-app/src/host/hooks.rs:122 owner", T+"s10_apply/entries.rs:221 copy wrapper", T+"s10_apply/entries.rs:229 copy expected escaping chain", H+"fixtures.rs:478 copy wrapper_script (inverse)"],
 ["s10_27 builds its expectation with the product's own escaping (replace '\"'->'\\\\\"', '\\''->'\\\\047'): an escaping defect is reproduced, not caught"],
 "Expected wrapper as a literal string in the test"))
M.append(m("transcript record of the session",
 "crates/forge-app/src/host (reader)", HARN+": session.rs transcript writers",
 [T+"s05_norms_capabilities_setups/selection.rs:98 copy user_text", T+"s05_norms_capabilities_setups/selection.rs:102 copy assistant_text",
  T+"s05_norms_capabilities_setups/selection.rs:107 copy tool_use", T+"s05_norms_capabilities_setups/selection.rs:112 copy tool_result", H+"session.rs:283 owner write_transcript"],
 ["Claude Code's transcript shape known in a chapter file instead of the harness session module"], "Move record builders to session.rs"))
# ---------------------------------------------------------------- harness: load refusals and in-memory loads
M.append(m("assertion of a load issue",
 H+"state.rs:127..165 Project::assert_refused*/assert_loads/load_errors (through pack validate)", HARN+": one trait LoadIssues with the assertions, implemented by the binary run only (refusals moved into the suite)",
 [H+"state.rs:119 owner Project::load_errors", H+"state.rs:127 dead Project::assert_refused", H+"state.rs:140 owner assert_refused_at", H+"state.rs:154 owner assert_refused_saying", H+"state.rs:165 owner assert_loads",
  R+":78 copy Load::load_errors", R+":86 copy Load::assert_loads", R+":94 copy Load::assert_refused", R+":107 copy Load::assert_refused_at", R+":121 copy Load::assert_refused_saying"],
 ["load failed: harness = `pack validate` exit 1; refusals = Catalog::load Err and non-empty issues", "bodies of the assert_* are verbatim; only the issue source differs"],
 "Move the refusal cases into the behaviour suite (INV8) and delete Load; else a shared trait in forge_tests"))
M.append(m("load issues as forge pack validate reports them",
 "crates/forge-app/src/pack/mod.rs:46 (product validate)", "product forge pack validate (tests call the binary)",
 ["crates/forge-app/src/pack/mod.rs:46 owner validate", R+":57 copy Load::issues"],
 ["a refusal only BundledChecks::Full raises: validate reports it, Load::issues (Trusted) does not", "Load::issues drops severity; failed = Err, validate = any Error"],
 "Delete Load::issues; tests run the binary"))
M.append(m("registry of the code compiled into this Forge",
 "crates/forge-cli/src/code.rs:7 registry", "forge-cli code::registry (the composition root)",
 ["crates/forge-cli/src/code.rs:7 owner registry", R+":17 copy REGISTRY"],
 ["a new code kind registered in code.rs: the binary accepts a pack referencing it, refusals.rs refuses it (missing registration)"],
 "Tests go through the binary; else forge-cli exports registry() to its own test target only"))
M.append(m("in-memory catalog load of test packs",
 "crates/forge-app/src/hook/runtime/planning.rs:237 (product load)", "product Catalog::load from the binary; no library-level loads in tests (INV8)",
 ["crates/forge-app/src/hook/runtime/planning.rs:237 owner (product)", R+":57 copy Load::issues load", G+":120 copy Acme::guard load", C+":66 copy truth load",
  "crates/forge-packs/src/source.rs:114 owner FileTree::project_from_files (pub only for these tests)"],
 ["bundled tree: guard.rs FileTree::empty + its own bundled_commands walk; refusals/conditions FileTree::bundled", "permissions: guard.rs Permissions::All vs product"],
 "Remove the library test targets; make project_from_files crate-private"))
M.append(m("inventory with no compiled pack code",
 "crates/forge-sdk/src/registry.rs:301 (Inventory trait)", "none needed once library tests go (INV8); else one stub in a shared dev-only crate",
 [G+":30 copy NoCode", G+":33 copy code", G+":37 copy builtins", G+":41 copy grammars", G+":45 copy data_schema", G+":49 copy check_ast_grep",
  C+":18 copy NoCode", C+":21 copy code", C+":25 copy builtins", C+":29 copy grammars", C+":33 copy data_schema", C+":37 copy check_ast_grep"],
 ["builtins: guard.rs returns forge_guard::builtins(), conditions.rs none -> a condition test referencing a guard builtin is refused in conditions.rs and accepted in guard.rs"],
 "Delete with the library test targets"))
M.append(m("bundled command models",
 "crates/forge-packs/src/source.rs:67 FileTree::bundled + Catalog::load", "forge-packs loader (one reader per on-disk format, DR9)",
 ["crates/forge-packs/src/source.rs:67 owner", G+":149 copy bundled_commands (parse_strict + serde)", G+":150 copy walk", G+":167 copy reader", G+":606 delegate bundled_models (Guard::models)", "crates/forge-guard/src/guard.rs:150 owner Guard::models (pub only for the test)"],
 ["a bundled command model the loader refuses or rewrites (fact refs, id rules): guard.rs builds its guard from it anyway"],
 "Delete; Guard::models crate-private"))
M.append(m("project pack files written below .forge",
 H+"pack.rs:130 Pack::write_into / project.rs:242 Project::pack", HARN+": Pack::files is the one layout",
 [H+"pack.rs:138 owner Pack::files", H+"pack.rs:148 owner Pack::write_items", H+"project.rs:242 delegate Project::pack", H+"project.rs:254 local Project::items",
  R+":38 copy Load::pack", R+":45 copy Load::items", R+":52 copy Load::rule", R+":28 copy Load (in-memory .forge)"],
 ["Pack::new(\"\").child(c) items: Load::items writes the child's files below .forge (Pack::files includes children), write_items writes only self.files"],
 "Delete Load (move refusal cases into the suite)"))
M.append(m("pack item directory of a kind",
 "crates/forge-packs/src/load/layout.rs:14", "forge-packs layout (harness restates it as the spec-02 layout oracle, once)",
 ["crates/forge-packs/src/load/layout.rs:14 owner", H+"pack.rs:74 delegate Pack::rule", H+"pack.rs:79 delegate policy", H+"pack.rs:84 capability", H+"pack.rs:89 catalogue", H+"pack.rs:94 role", H+"pack.rs:99 tool", H+"pack.rs:104 command", H+"pack.rs:109 setup", H+"pack.rs:114 data",
  H+"project.rs:260 delegate Project::rule", H+"project.rs:237 copy personal_yaml path"],
 ["agree today; a renamed kind directory in the loader breaks every test at once (wanted)"], "Keep pack.rs as the one oracle table"))
# ---------------------------------------------------------------- harness: pack test trials
M.append(m("pack test cases as trials",
 "crates/forge-app/src/pack/rules.rs:55, pack/catalogue.rs:36, forge-tools/src/audit.rs:74 (product case kinds)", "product `pack test` (the trial list read from its own output, not re-derived from pack dump)",
 ["crates/forge-app/src/pack/rules.rs:55 owner", "crates/forge-app/src/pack/catalogue.rs:36 owner", "crates/forge-tools/src/audit.rs:74 owner", H+"pack_test.rs:30 copy CASE_KEYS", H+"pack_test.rs:49 copy names",
  "crates/forge-tests/tests/packs/main.rs:15 glue main"],
 ["rule with tests.fails (packs/python/pytest/rules/run.yaml): pack test runs it, names() lists no trial, a failing fails case never fails cargo t",
  "catalogue tests is a list (packs/python/catalogues/helpers.yaml): tests['match'] is Null, every catalogue case is missing from the trials"],
 "Derive trial names from `pack test --list --json` (or the pack test lines) only"))
M.append(m("trial name of a pack test case",
 H+"pack_test.rs:40 trial_name", HARN+": pack_test::trial_name",
 ["crates/forge-app/src/pack/test.rs:28 owner (product line)", H+"pack_test.rs:40 owner trial_name", H+"pack_test.rs:125 delegate line_name"], ["agree today"], "-"))
M.append(m("cargo profile of the binary under test",
 H+"paths.rs:59 BUILD_PROFILE", HARN+": paths::BUILD_PROFILE",
 [H+"paths.rs:59 owner BUILD_PROFILE", H+"bin/forge-t.rs:22 copy literal forge-test", H+"paths.rs:70 copy message restating the build command", H+"paths.rs:7 copy module doc (says debug)"],
 ["module doc says <target>/debug/claude-forge, code uses <target>/forge-test/claude-forge"], "forge-t imports paths::BUILD_PROFILE (same crate)"))
# ---------------------------------------------------------------- fixtures: projects
M.append(m("committed applied project",
 H+"fixtures.rs:368 ready", HARN+": fixtures::ready(packs) (python_shop and Selector::project built on it)",
 [H+"fixtures.rs:368 owner ready", H+"fixtures.rs:343 copy python_shop", H+"selector.rs:209 copy Selector::project", T+"s04_rules/policies/behaviours.rs:10 copy behaviour_project",
  T+"s04_rules/policies/guards.rs:13 copy deploy_project", T+"s04_rules/policies/guards.rs:22 copy ephemeral_project", T+"s05_norms_capabilities_setups/catalogues.rs:185 delegate session_billing",
  T+"s05_norms_capabilities_setups/capabilities.rs:81 copy unreachable_selector", "46 inline `p.file(\"app.txt\",\"x\\n\").commit(\"init\"); p.apply();` across policies/*.rs, setups.rs, s07, s08"],
 ["python_shop runs uv lock first; Selector::project adds bundled_off and consent; otherwise the same init/apply/commit"], "ready takes options; "+CI+": count of `commit(\"init\")` followed by apply outside fixtures.rs"))
M.append(m("committed project holding one pack, not applied",
 "none", HARN+": fixtures::committed(pack)",
 [T+"s10_apply/entries.rs:18 copy project_with", T+"s12_distribution/roots.rs:26 copy project (= project_with(todo_pack()))", T+"s10_apply.rs:29 copy fresh", T+"s10_apply.rs:77 copy served (fresh + 2 files)", T+"s05_norms_capabilities_setups/setups.rs:21 copy ignore_project"],
 ["byte-identical bodies today"], "Harness helper"))
M.append(m("minimal python project",
 "none", HARN+": fixtures::python_project(pyproject) without uv lock/apply",
 [H+"fixtures.rs:343 owner python_shop (with uv lock+apply)", T+"s06_tools/config.rs:30 copy PYPROJECT const", "31 pyproject literals across tests and src", T+"s09_session/entries.rs:113 copy inline shop", T+"s09_session/plan.rs:18 copy", T+"s09_session/pre_tool.rs:148 copy pytest_project",
  T+"s09_session/start.rs:79 copy", T+"s09_session/start.rs:104 copy", T+"s09_session/start.rs:189 copy python_app", T+"s10_apply/apply.rs:264 copy", T+"s10_apply/tools.rs:11 copy python", T+"s06_tools/config.rs:8 copy python_with",
  T+"s06_tools/audit.rs:13 copy audited", T+"s06_tools/invocation.rs:125 copy ruff_project", T+"s05_norms_capabilities_setups/setups.rs:705 copy inline"],
 ["python(None) means 'requirements.txt with ruff' (Option for meaning)"], "Harness helper; "+CI+": no `[project]\\nname` literal outside fixtures.rs"))
M.append(m("python project type-checked with ty",
 H+"fixtures.rs:328 ty_rule", HARN+": fixtures::ty_project",
 [H+"fixtures.rs:328 owner ty_rule", H+"uv.rs:88 copy six_project", T+"s06_tools/provisioning.rs:22 copy ty_project", T+"s06_tools/servers.rs:300 copy served_project", T+"s08_runs/steps.rs:677 copy inline",
  T+"s06_tools/config.rs:17 copy ty_rule_project", T+"s06_tools/config.rs:134 copy inline ty rule", T+"s06_tools/config.rs:180 copy inline", T+"s06_tools/config.rs:295 copy inline"],
 ["same shape; ty rule JSON typed 4 times in config.rs"], "Harness helper"))
M.append(m("gg project with a tool and the t/no-todo rule",
 H+"gg.rs:172 gg_project", HARN+": gg::gg_project(tool, rule)",
 [H+"gg.rs:172 owner gg_project", T+"s06_tools/resolution.rs:8 copy with_tool", T+"s06_tools/versions.rs:8 copy with", T+"s06_tools/support.rs:93 copy out_project", T+"s06_tools/reading.rs:244 copy unread_project",
  T+"s06_tools/invocation.rs:8 copy inline", T+"s06_tools/invocation.rs:20 copy inline", T+"s06_tools/invocation.rs:59 copy inline", T+"s06_tools/invocation.rs:79 copy inline", "about 13 more inline copies (s06 reading/resolution/versions, s07_31)"],
 ["gg_project writes 't' and 'no-todo' separately while fixtures::RULE is 't/no-todo'", "unread_project/project_only use Value::Null as an 'absent' sentinel (DR4)"], "gg_project takes tool and rule"))
M.append(m("gg tool fixture lint templates",
 H+"gg.rs:53 gg", HARN+": gg.rs consts",
 [H+"gg.rs:62 owner lint template", T+"s06_tools/versions.rs:22 copy TODO template", R+":1301 copy TODO template", T+"s06_tools/versions.rs:23 copy FIXME template", T+"s06_tools/resolution.rs:242 copy gg2 FIXME"],
 ["gg() changes its template: versions.rs TODO stops matching the tool it stands for"], "Export the template from gg.rs"))
M.append(m("gg tool with version ranges",
 T+"s06_tools/versions.rs:16 ranged", HARN+": gg::ranged",
 [T+"s06_tools/versions.rs:16 owner ranged", R+":1304 copy ranged"], ["verbatim"], "Move to harness"))
M.append(m("grep rule fixture with match and no_match cases",
 H+"fixtures.rs:87 grep_rule_at", HARN+": fixtures::grep_rule_at (gg::grep_rule delegates)",
 [H+"fixtures.rs:87 owner grep_rule_at", H+"fixtures.rs:76 delegate grep_rule_in", H+"gg.rs:133 copy grep_rule", H+"gg.rs:167 copy file_case shape",
  T+"s04_rules/rules/patterns.rs:20 copy grep_entry_rule", R+":975 copy grep_entry_rule", T+"s09_session/post_tool.rs:30 copy FIXME rule"],
 ["no_match text: grep_rule 'nothing to see\\n', grep_rule_at 'fine\\n'", "grep_rule(pattern) always describes itself as 'No TODO is left in the text files.' whatever the pattern (s10_77 pins that for a FIXME rule)"],
 "grep_rule delegates; description from the pattern"))
M.append(m("rule item with one enforcement and a match case",
 "none (several builders)", HARN+": one fixtures::rule(enforcement, case)",
 [T+"s04_rules/rules.rs:18 copy rule_with", R+":812 copy rule_with", H+"gg.rs:147 copy shell_rule", T+"s04_rules/rules/files_run.rs:18 copy shell_rule", T+"s04_rules/rules/files_run.rs:9 copy files_rule",
  R+":795 copy files_rule", T+"s08_runs.rs:63 copy files_rule (other contract)", H+"gg.rs:123 copy run_rule"],
 ["shell_rule: gg.rs scoped, phase given, case a.txt BROKEN; files_run.rs unscoped, phase lint, case src/a.txt", "files_rule names two contracts (files_run.rs fixture case vs s08_runs.rs clean whole action)"],
 "One builder; distinct names"))
M.append(m("ruff S307 rule item of a test",
 T+"s06_tools/support.rs:17 ruff_rule", HARN+": fixtures::ruff_rule (scoped to **/*.py)",
 [T+"s06_tools/support.rs:17 owner ruff_rule", T+"s04_rules/rules/tool_keys.rs:9 copy ruff_rule (unscoped)", R+":1112 copy ruff_rule (tool entry)", R+":1183 copy ruff_rule (codes)",
  T+"s04_rules/rules/patterns.rs:335 copy inline s04_42", T+"s06_tools/audit.rs:8 delegate eval_rule"],
 ["unscoped (tool_keys, refusals:1112): counts as the formatter of every file apply writes (10.13), support.rs's comment says why it is scoped"], "Move to harness; one name"))
M.append(m("policy item of a test",
 T+"s04_rules/policies.rs:17 guard", HARN+": fixtures::guard_policy(command, tests)",
 [T+"s04_rules/policies.rs:17 owner guard", G+":175 copy guard", T+"s04_rules/policies.rs:26 delegate deploy_guard", G+":180 copy deploy", G+":26 copy deny deploy reason",
  T+"s04_rules/policies.rs:35 owner decider_policy", G+":184 copy decider", R+":673 copy decider_policy", T+"s04_rules/policies.rs:44 owner behaviour_policy",
  H+"fixtures.rs:112 copy deny_policy (rm -r)", H+"fixtures.rs:319 copy no_rm_policy (any rm)"],
 ["guard()/decider_policy() hard-code tests matching 'deploy prod'/'npx cowsay' whatever command or decider: s04_100's prisma guard carries a false match case (pack test fails it)",
  "guard.rs guard has no tests (Acme::guard patches them in)", "deny_policy denies rm with -r flags, no_rm_policy any rm"],
 "tests derived from the command given; one harness builder"))
M.append(m("hook permission policy of 04.96",
 T+"s04_rules/policies/permissions.rs:77", "forge-tests suite",
 [T+"s04_rules/policies/permissions.rs:77 owner", G+":581 copy s04_96 policy"], ["verbatim; guard.rs names the tool via Debug, product via strum Display"], "Delete guard.rs copy (INV8)"))
M.append(m("refusal-test helper copied out of the suite",
 "crates/forge-tests/tests/forge (suite helpers)", HARN+": fixtures module, used by both (or the refusal cases move into the suite)",
 [T+"s02_packs/items.rs:223 owner nonroot_rule", R+":224 copy nonroot_rule", T+"s02_packs/items.rs:8 owner replacing", R+":234 copy replacing", T+"s03_conditions/roles.rs:25 owner role", R+":599 copy role",
  T+"s04_rules/rules/fix_tests.rs:20 owner shell fix", R+":911 copy shell fix", T+"s04_rules/rules/patterns.rs:9 owner print_rule", R+":985 copy print_rule"],
 ["verbatim today"], "Move into fixtures or move refusals.rs into the suite"))
M.append(m("rule document edits in refusal tests",
 "none", "one fn each in the refusal module (or serde_json helpers in harness)",
 [R+":712 copy drop_field", R+":914 copy drop_field", R+":968 copy drop_field", R+":804 copy push_enforce", R+":996 copy push_enforce", R+":1105 copy push_enforce"],
 ["identical"], "One definition at file level"))
M.append(m("pack declaring the machine fact acme.mode",
 H+"fixtures.rs:30 facts_pack", HARN+": fixtures::facts_pack",
 [H+"fixtures.rs:30 owner facts_pack", T+"s04_rules/rules/file_scope.rs:198 copy machine_fact_pack"], ["description differs"], "Use facts_pack"))
M.append(m("workspace units pack",
 H+"fixtures.rs:143 units_pack", HARN+": fixtures::units_pack",
 [H+"fixtures.rs:143 owner units_pack", T+"s03_conditions/files_units.rs:20 copy workspace_pack", T+"s03_conditions/conditions.rs:66 copy inline subset"], ["members/skip only in workspace_pack"], "Extend units_pack"))
M.append(m("whether a probe pack is active",
 T+"s03_conditions/facts.rs:11 active_at_root", HARN+": fixtures::pack_active (status) or one probe helper",
 [T+"s03_conditions/facts.rs:11 owner active_at_root", T+"s03_conditions/conditions.rs:21 copy closure active", T+"s03_conditions/facts.rs:104 copy closure kinds", H+"fixtures.rs:165 copy pack_active (status JSON)"],
 ["active_at_root: marker finding exists; pack_active: status active/why fields"], "One helper"))
M.append(m("forge check with one more variable",
 T+"s03_conditions/conditions.rs:203 checked_with", "same module",
 [T+"s03_conditions/conditions.rs:203 owner checked_with", T+"s03_conditions/facts.rs:156 copy inline (no ran check)"], ["inline copy lacks the exit check"], "Use checked_with"))
M.append(m("no-increase TODO rule",
 H+"fixtures.rs:289 NO_MORE_HACKS", HARN+": fixtures::NO_MORE_HACKS",
 [H+"fixtures.rs:289 owner", T+"s08_runs/change.rs:240 copy", T+"s08_runs/change.rs:356 copy", T+"s07_decisions/personal_accept_settings.rs:250 copy counted"], ["identical JSON"], "Use the const"))
M.append(m("advice-only gg out project",
 "none", HARN+": gg helper",
 [T+"s08_runs/change.rs:201 copy", T+"s08_runs/change.rs:225 copy", T+"s08_runs/steps.rs:20 copy"], ["identical"], "Harness helper"))
M.append(m("capability items of the tests",
 H+"fixtures.rs:102 capability", HARN+": fixtures::capability",
 [H+"fixtures.rs:102 owner capability", H+"fixtures.rs:309 copy const", T+"s07_decisions/file_and_decisions.rs:370 copy inline", T+"s09_session/triggers.rs:19 copy bread", T+"s05_norms_capabilities_setups/selection.rs:24 copy bread", T+"s09_session/triggers.rs:9 copy BREAD_TEXT"],
 ["bread text: triggers.rs '…bake it at 230 C.', selection.rs '…230 C for forty minutes.'; one returns Pack, the other Value"], "One bread in harness"))
M.append(m("`claude-forge use` as the agent runs it",
 "none", HARN+": Project::use_as_agent(dir, args)",
 [T+"s05_norms_capabilities_setups/capabilities.rs:38 copy use_cap", T+"s05_norms_capabilities_setups/migrations.rs:9 copy use_guide", T+"s05_norms_capabilities_setups/catalogues.rs:46 copy use_from"], ["use_from adds cwd"], "Harness helper"))
M.append(m("apply --user consenting to the selector",
 H+"project.rs:433 apply_user + selector.rs:194 consent", HARN+": Selector::consent with options",
 [H+"project.rs:433 owner apply_user", H+"selector.rs:194 owner consent", T+"s05_norms_capabilities_setups/capabilities.rs:55 copy apply_user"], ["options re-built"], "Extend consent"))
M.append(m("timeout of the test selector configuration",
 H+"selector.rs:185 Selector::configure", HARN+": one named const",
 [H+"selector.rs:185 owner configure (3000 ms)", T+"s05_norms_capabilities_setups/capabilities.rs:49 copy selector_config (500 ms)"], ["500 ms vs 3000 ms for one test selector"], "Named const"))
M.append(m("shipped selector configuration read",
 "crates/forge-capabilities/src/config.rs:78", "product; tests read it through the binary",
 ["crates/forge-capabilities/src/config.rs:78 owner", H+"selector.rs:34 copy shipped", H+"selector.rs:46 copy shipped_config_path (reads a product crate source file)"],
 ["a value line 'model: x # comment': product YAML gives 'x', harness gives 'x # comment'"], "Read through forge (or a parsed YAML)"))
M.append(m("decision lines of the capability log",
 "crates/forge-capabilities/src/log.rs:44/97", "product; harness selector::decisions the one test reader",
 ["crates/forge-capabilities/src/log.rs:97 owner", H+"selector.rs:242 copy decisions", H+"selector.rs:261 copy Decision", T+"s05_norms_capabilities_setups/selection.rs:465 copy inline s05_48", T+"s05_norms_capabilities_setups/selection.rs:58 delegate decided"],
 ["agree today; three tab-column readers"], CI+": no `split('\\t')` in tests"))
M.append(m("norms files a project holds",
 "crates/forge-apply/src/desired/norms.rs:37", "product; one harness oracle",
 ["crates/forge-apply/src/desired/norms.rs:37 owner", T+"s05_norms_capabilities_setups.rs:21 copy norms_files", T+"s10_apply.rs:39 copy norms_file", T+"s05_norms_capabilities_setups/norms.rs:11 copy is_unit_set_file", T+"s05_norms_capabilities_setups.rs:41 copy norms defaults line"],
 ["norms_files lists by directory (unreadable dir -> empty), norms_file reads forge.lock"], "One harness fn"))
M.append(m("forge block markers in a text",
 "crates/forge-apply/src/edit/block.rs:9", "product; one harness oracle",
 ["crates/forge-apply/src/edit/block.rs:9 owner", T+"s10_apply.rs:47 copy unmarked", T+"s10_apply/tools.rs:191 copy inline marker parser"],
 ["a user line '# forge: keep' outside the block: unmarked drops it, the product keeps it"], "Match BEGIN/END lines only"))
M.append(m("record entries of a record file",
 "crates/forge-apply/src/record.rs:406", "product; harness record.rs one oracle (DR9 accepted for tests)",
 ["crates/forge-apply/src/record.rs:406 owner", H+"record.rs:14 copy record_entries", H+"record.rs:11 copy entry map", T+"s10_apply.rs:63 copy key_path", T+"s10_apply/apply.rs:12 delegate recorded_paths"],
 ["path = [\"a,b\", \"c\"]: key_path gives a.b.c, product a,b.c", "string with \\\\: harness keeps it doubled"], "Parse with the toml crate in the harness"))
M.append(m("Forge version pinned in a lock",
 "crates/forge-launcher/src/pin.rs:64", "product launcher; harness writer",
 ["crates/forge-launcher/src/pin.rs:64 owner", H+"record.rs:54 copy pin_version_at", H+"record.rs:47 delegate pin_version"],
 ["lock with 'forge = ' not as first key: harness replaces it, launcher requires the first key"], "Harness writes the first key"))
M.append(m("reviewer definition path",
 "crates/forge-apply/src/desired/mod.rs:122 / host REVIEWER", "product host module; one test helper",
 ["crates/forge-apply/src/desired/mod.rs:122 owner", T+"s10_apply/tools.rs:115 copy reviewer", T+"s10_apply/apply.rs:201 copy inline", T+"s10_apply/remove.rs:158 copy inline"], ["agree"], "Use reviewer()"))
M.append(m("local release served over loopback",
 "none", HARN+": release::serve_release",
 [T+"s12_distribution/install.rs:38 copy release", T+"s12_distribution/launcher.rs:74 copy release_server", T+"s12_distribution/update.rs:25 copy release_999"], ["release_999 writes a script binary"], "Harness helper"))
M.append(m("program run with variables set and removed",
 H+"release.rs:87 run_program", HARN+": Forge::envs(&[(k, Option<v>)])",
 [H+"release.rs:87 owner run_program", H+"run.rs:67 owner Forge::envs", T+"s12_distribution/roots.rs:11 copy apply_with", T+"s12_distribution/update.rs:70 copy 5-arg run_program x4"], ["agree"], "One builder"))
M.append(m("whether a run is a launcher stub's",
 H+"release.rs:81 launched", HARN+": release::launched",
 [H+"release.rs:81 owner launched", T+"s12_distribution/launcher.rs:221 copy starts_with('launched')", T+"s12_distribution/roots.rs:108 copy", T+"s12_distribution/launcher.rs:226 copy"], ["agree"], "Use launched"))
M.append(m("pack whose rules each run a missing tool",
 T+"s09_session/start.rs:165 unchecked", HARN+": fixtures::unchecked",
 [T+"s09_session/start.rs:165 owner unchecked", T+"s11_outputs_cli.rs:701 copy unchecked"], ["byte-identical"], "Move to harness"))
M.append(m("virtual environment with the project installed",
 T+"s06_tools/resolution.rs:29 venv_with_app", HARN+": uv helper make_venv(installed)",
 [T+"s06_tools/resolution.rs:29 owner venv_with_app", T+"s09_session/start.rs:200 copy install_in_venv", T+"s09_session/start.rs:206 copy make_venv", T+"s06_tools/invocation.rs:208 copy inline", T+"s06_tools/invocation.rs:242 copy inline",
  T+"s06_tools/resolution.rs:116 copy inline (--no-deps)", T+"s06_tools/resolution.rs:136 copy inline", T+"s09_session/start.rs:252 copy inline pip install", T+"s06_tools/provisioning.rs:418 copy editable_project", T+"s06_tools/resolution.rs:438 copy inline editable"],
 ["s06_20_b installs --no-deps, others with deps"], "Harness helper"))
M.append(m("background action's process id",
 "none", HARN+": a helper reading the pid file and panicking when absent",
 [T+"s08_runs/steps.rs:527 copy (panics)", T+"s08_runs/steps.rs:572 copy (unwrap_or_default)", T+"s08_runs/steps.rs:594 copy (unwrap_or_default)", T+"s06_tools/servers.rs:233 copy (unwrap_or_default)"],
 ["empty pid file: s08_38 panics; s08_38_b, s08_68, s06_126_d take pid 0 -> Pid::from_raw(0)=None -> process_alive false -> 'process gone' passes vacuously"],
 "One helper that panics"))
M.append(m("git status lines of the working tree",
 T+"s09_session/support.rs:62 git_status", HARN+": Project::git_status",
 [T+"s09_session/support.rs:62 owner", T+"s06_tools/audit.rs:105 copy", T+"s06_tools/servers.rs:102 copy", T+"s04_rules/rules/files_run.rs:461 copy", T+"s05_norms_capabilities_setups/capabilities.rs:324 copy"], ["agree"], "Move to Project"))
M.append(m("git commit argument list",
 H+"project.rs:363 commit", HARN+": one private fn",
 [H+"project.rs:363 owner commit", H+"project.rs:370 copy commit_staged"], ["agree"], "Private fn"))
M.append(m("this machine's OS as policies name it",
 "crates/forge-app/src/pipeline.rs:108 this_os", "product; test oracle a literal per platform",
 ["crates/forge-app/src/pipeline.rs:108 owner", T+"s04_rules/policies.rs:62 copy here_and_other"],
 ["OS 'freebsd': product Linux, test 'freebsd'"], "cfg-based literal in the test"))
M.append(m("dated codes of a bundled tool",
 "crates/forge-packs/src/load/support/tool.rs:277", "forge-packs loader; tests read through pack dump",
 ["crates/forge-packs/src/load/support/tool.rs:277 owner", T+"s06_tools/invocation.rs:279 copy bundled_dated_codes", T+"s06_tools/support.rs:28 copy bundled_without_provision (bundled-only keys)"],
 ["a new key in codes: test takes it as a code", "a new bundled-only section: every test using bundled_without_provision fails at load"], "Read the shape from pack dump's typed output"))
M.append(m("crate layer map",
 "ARCHITECTURE.md Crates table", "ARCHITECTURE.md table, checked by one CI script",
 ["ARCHITECTURE.md:56 owner", T+"main.rs:34 copy MAP", T+"main.rs:53 copy ONLY", "scripts/ci/architecture.py copy (CI layer checks)"],
 ["forge-hooks (no such crate) at 5; forge-launcher at 1 (ARCHITECTURE: —); forge-tests at 7 (ARCHITECTURE: —)"], "Parse the table in one place (architecture.py) and delete the test"))
M.append(m("expected product texts in tests",
 "product consts (forge-app hook/review.rs, decide/pre.rs, turn.rs, capabilities deliver.rs, apply desired/commit.rs, host/hooks.rs)", "spec text, written once in the harness per spec item",
 [H+"fixtures.rs:243 copy BY_HAND", H+"fixtures.rs:246 copy", H+"fixtures.rs:248 copy", H+"fixtures.rs:260 copy TODO_MSG", H+"fixtures.rs:272 copy NOTE_MSG", H+"fixtures.rs:286 copy SHIPIT_REASON",
  T+"s09_session/support.rs:16 copy", T+"s09_session/support.rs:18 copy", T+"s09_session/support.rs:20 copy", T+"s09_session/support.rs:22 copy", T+"s09_session/support.rs:24 copy", T+"s09_session/support.rs:26 copy", T+"s09_session/support.rs:28 copy", T+"s09_session/support.rs:30 copy",
  T+"s05_norms_capabilities_setups/selection.rs:21 copy ON_DEMAND_HEADING", T+"s10_apply/entries.rs:226 copy", T+"s10_apply/tools.rs:164 copy", T+"s05_norms_capabilities_setups/catalogues.rs:201 copy given_for", T+"s08_runs.rs:25 copy SAYS", T+"s03_conditions/environments.rs:14 copy RULE", H+"fixtures.rs:173 owner RULE"],
 ["TODO_MSG/NOTE_MSG/SHIPIT_REASON repeat TODO_RULE/NOTE_RULE/SHIPIT_DENY text by hand", "same const name NOT_INSTALLED means two texts (entries.rs vs managers.rs)"], "Derive the message from the fixture it describes; one support module of spec texts"))
M.append(m("report section keys in order",
 "crates/forge-app/src/status (section table)", "product; test pins spec 11 list once",
 ["crates/forge-app/src/status owner", T+"s11_outputs_cli.rs:314 copy SECTIONS", T+"s11_outputs_cli.rs:339 copy headings", T+"s11_outputs_cli.rs:368 copy order"], ["three lists in one file"], "One const"))
M.append(m("bundled packs active in a text project",
 H+"fixtures.rs:196 bundled_off", HARN+": bundled_off from pack dump",
 [H+"fixtures.rs:196 owner bundled_off", T+"s07_decisions/personal_accept_settings.rs:136 copy hard-coded list"], ["a new bundled pack active on text projects changes the s07_27 tour"], "Use bundled_off"))
M.append(m("text written for a test file",
 H+"project.rs:202 Project::file (as is)", HARN+": one rule (dedent explicitly opted in)",
 [H+"project.rs:202 owner Project::file", H+"yaml.rs:7 copy Doc (dedents)", H+"yaml.rs:36 copy dedent", H+"pack.rs:68 copy Pack::file (dedents)"],
 ["Pack::file('setups/s/t.py', '  x = 1\\n') writes 'x = 1\\n'; Project::file writes '  x = 1\\n'"], "Name the dedenting form"))
# ---------------------------------------------------------------- tests pinning one behaviour twice
def dup(concept, a, d):
    M.append(m(concept, "none (two tests)", "one test per spec item (the item it is named after)", a, [d], "CI: each spec item id maps to one test-name prefix; nextest list --message-format json checks no behaviour is asserted under two ids"))
dup("guard behaviours 04.96-04.115 tested twice", [G+":251..581 test s04_96..s04_115 (library API)", T+"s04_rules/policies/guards.rs:42..268 test s04_96..s04_115 (binary)", T+"s04_rules/policies/permissions.rs:77 test s04_96"],
    "same test names in two binaries: nextest -E 'test(/s04_99/)' runs both; forge-guard's run Guard::decide, not the binary (INV8)")
dup("refusal tests numbered under another spec item", [R+":203 test s02_16_a (pins 02.14)", T+"s02_packs/activation.rs:159 test s02_14", T+"s02_packs/activation.rs:178 test s02_16"], "cargo t -E 'test(/s02_14_/)' misses refusals.rs:203")
dup("pack validate exits 1 on a load issue", [T+"s02_packs/validation.rs:23 test s02_51", T+"s02_packs/validation.rs:83 test s02_58", T+"s02_packs/validation.rs:132 test s02_61"], "three tests pin exit 1; refused rule setup copied six times")
dup("a condition is judged per unit", [T+"s02_packs/activation.rs:68 test s02_9", T+"s03_conditions/conditions.rs:42 test s03_3"], "same units and paths; pack when vs rule when")
dup("a machine fact is computed at run time", [T+"s03_conditions/conditions.rs:140 test s03_10", T+"s03_conditions/facts.rs:147 test s03_32"], "same ACME_MODE run")
dup("uv exclude-newer held at the root", [T+"s03_conditions/files_units.rs:194 test s03_23_b", T+"s03_conditions/files_units.rs:232 test s03_3_c"], "same assertions")
dup("pre-turn-changes deny names the discarded file", [T+"s04_rules/policies/file.rs:87 test s04_91 (third part)", T+"s04_rules/policies/guards.rs:268 test s04_115"], "same policy and assertion")
dup("marker finding is an error in the full report", [T+"s04_rules/rules/file_scope.rs:241 test s04_14", T+"s04_rules/rules/file_scope.rs:266 test s04_16 (second half)"], "re-pin")
dup("an unreachable selector leaves the prompt hook silent", [T+"s05_norms_capabilities_setups/capabilities.rs:275 test s05_46", T+"s05_norms_capabilities_setups/capabilities.rs:367 test s05_61"], "same project and assertion")
dup("an audit listed per tool enforcement", [T+"s06_tools/audit.rs:45 test s06_104", T+"s06_tools/audit.rs:113 test s06_111_a"], "subset")
dup("a code switched off by config is an unsatisfied audit", [T+"s06_tools/audit.rs:88 test s06_108", T+"s06_tools/audit.rs:161 test s06_113"], "same setup")
dup("uncovered version note", [T+"s06_tools/resolution.rs:293 test s06_28", T+"s06_tools/versions.rs:59 test s06_36"], "s06_28 asserts the note s06_36 asserts without uncovered: absent: the option's effect is not shown")
dup("personal layers given to the session", [T+"s06_tools/config.rs:285 test s06_69_a", T+"s06_tools/config.rs:295 test s06_69_b", T+"s09_session/start.rs:79 test s09_27"], "same two outputs")
dup("an absent pin installed when downloads are allowed", [T+"s06_tools/provisioning.rs:77 test s06_85", T+"s06_tools/resolution.rs:186 test s06_24_a"], "overlap")
dup("a pinned tool's launcher dir on the session PATH", [T+"s06_tools/provisioning.rs:359 test s06_101_a", T+"s09_session/start.rs:64 test s09_26"], "same env-file assertion")
dup("check outside git does not run", [T+"s08_runs/change.rs:53 test s08_3_a", T+"s08_runs/steps.rs:791 test s08_62 not_run case"], "same exit 2")
dup("full report finds at app.txt without record", [T+"s08_runs/change.rs:73 test s08_4", T+"s08_runs/steps.rs:722 test s08_49"], "same assertion")
dup("commit check caps a rule run at 15", [T+"s08_runs/change.rs:261 test s08_6_k", T+"s08_runs/steps.rs:749 test s08_51"], "subset")
dup("a change to forge.lock is refused as internal", [T+"s09_session/entries.rs:243 test s09_13", T+"s09_session/pre_tool.rs:49 test s09_42"], "same deny")
dup("an unattended permission request gets a verdict", [T+"s09_session/entries.rs:250 test s09_14", T+"s09_session/review.rs:100 test s09_86", T+"s09_session/state.rs:12 test s09_100"], "three tests")
dup("Stop without a turn judges every uncommitted change", [T+"s09_session/turn.rs:8 test s09_32 last assertion", T+"s09_session/stop.rs:159 test s09_77"], "re-pin")
dup("the stop-blocks budget", [T+"s09_session/turn.rs:48 test s09_37", T+"s09_session/stop.rs:81 test s09_73"], "same 3-blocks-then-through")
dup("only the Bash pre-tool entry fails closed", [T+"s09_session/entries.rs:44 test s09_1", T+"s09_session/state.rs:139 test s09_111"], "s09_1's table pins onFailure")
dup("shared record identical across clones", [T+"s10_apply/apply.rs:70 test s10_4", T+"s10_apply/record.rs:22 test s10_53"], "same forge.lock equality")
dup("the user-lock ask entry", [T+"s10_apply/entries.rs:120 test s10_21", T+"s10_apply/remove.rs:151 test s10_69"], "same ask")
dup("git hook recorded in the machine record", [T+"s10_apply/record.rs:8 test s10_52", T+"s10_apply/tools.rs:180 test s10_41"], "same")
dup("remove deletes the machine record", [T+"s10_apply/record.rs:34 test s10_54", "s10_60 test"], "same")
dup("the user lock pins nothing for the launcher", [T+"s10_apply/remove.rs:204 test s10_72", T+"s12_distribution/launcher.rs:147 test s12_30"], "text absence vs stub")
dup("launcher note under FORGE_NO_DOWNLOAD", [T+"s11_outputs_cli.rs:166 test s11_8", T+"s11_outputs_cli.rs:638 test s11_35"], "same note")
dup("explain of an unknown id exits 2", [T+"s11_outputs_cli.rs:260 test s11_14", T+"s11_outputs_cli.rs:413 test s11_22", T+"s11_outputs_cli.rs:570 test s11_31"], "three pins")
dup("--version names the program as invoked", [T+"main.rs:23 test smoke_version", T+"s11_outputs_cli.rs:271 test s11_15", T+"s11_outputs_cli.rs:630 test s11_34"], "three pins")
dup("diff exits 1 on drift / no git exits 2", [T+"s11_outputs_cli.rs:433 test s11_24", T+"s11_outputs_cli.rs:646 test s11_36", T+"s11_outputs_cli.rs:570 test s11_31"], "s11_31 repeats both")
dup("hook commands and git hook run claude-forge", [T+"s12_distribution/install.rs:48 test s12_5", T+"s10_apply/entries.rs:229 test s10_27", T+"s10_apply/tools.rs:167 test s10_40"], "weaker re-pin")
dup("session directory name sanitised", [T+"s09_session/state.rs:90 test s09_105", T+"s12_distribution/roots.rs:108 test s12_46"], "overlap")
dup("default state root", [T+"s12_distribution/roots.rs:46 test s12_42", T+"s12_distribution/roots.rs:82 test s12_45"], "re-pin")
dup("reviewer judged by internals refusal", [T+"s09_session/entries.rs:199 test s09_9", T+"s09_session/pre_tool.rs:49 test s09_42", T+"s09_session/pre_tool.rs:104 test s09_46"], "re-pin")
dup("advice gg out setup in advice tests", [T+"s08_runs/change.rs:201 test s08_6_g", T+"s08_runs/change.rs:225 test s08_6_i", T+"s08_runs/steps.rs:20 test s08_20"], "same setup, different assertions (setup dup only)")
dup("type service LSP client setup", [T+"s06_tools/servers.rs:579 test s06_133_a", T+"s06_tools/servers.rs:606 test s06_137"], "same initialize/didOpen/diagnostic steps")
dup("timed type question", [T+"s06_tools/servers.rs:681 test s06_162", T+"s06_tools/servers.rs:753 test s06_164_a", T+"s06_tools/servers.rs:878 test s06_163_b"], "closure copied; wall-clock ratios")
dup("tool cache listing without its lock", [T+"s06_tools/provisioning.rs:91 test s06_86", T+"s06_tools/provisioning.rs:125 test s06_88"], "listing copied")
dup("gg-lint npm tool setup", [T+"s06_tools/versions.rs:217 test s06_158_a", T+"s06_tools/versions.rs:271 s06_158_b", T+"s06_tools/versions.rs:318 s06_158_d", T+"s06_tools/versions.rs:330 s06_158_e"], "setup copied 4 times")
dup("pre-commit configured project applied with --pre-commit", [T+"s10_apply/apply.rs:98 s10_6", T+"s10_apply/tools.rs:167 s10_40", "s10_42, s10_44, s10_49", T+"s10_apply/remove.rs:85 s10_64"], "setup copied 6 times")
