import csv, json

INV = '/private/tmp/claude-503/s/086674814698/scratchpad/inv'
T = 'crates/forge-tests/src/'
H = 'crates/forge-core/src/world/home.rs'
LAYOUT = 'crates/forge-packs/src/load/layout.rs:14'
WIRE = 'crates/forge-app/src/host/wire.rs'
HOOKS = 'crates/forge-app/src/host/hooks.rs'
TH = 'test-harness'
PD = 'pack-data'

E = {}
def e(i, concept, family=TH, kind='test', same=(), rules=(), note=''):
    E[i] = (concept, family, kind, list(same), list(rules), note)

# ---- bin/forge-t.rs
e(3979, 'whether nextest arguments select the packs test binary', note='Only --test packs, --test=packs and binary(packs); `cargo t -E "binary_id(forge-tests::packs)"` gets --test forge prepended and selects nothing')
e(3980, 'test run of the workspace (build the binary, clear old runs, nextest)', kind='glue', same=[T+'paths.rs:59', T+'paths.rs:77'], rules=['LIT', 'DUP'], note='profile name "forge-test" and bin "claude-forge" written here again; paths::BUILD_PROFILE owns the profile name')
# ---- files.rs
e(3981, 'sha256 hex of bytes', 'paths-files', 'copy', ['crates/forge-core/src/hash.rs:11', 'crates/forge-core/src/hash.rs:46'], ['DUP'], 'harness may not import forge_*; per-byte format! hex; agrees with hash::hex')
e(3982, 'sha256 hex of a file', 'paths-files', 'delegate', ['crates/forge-core/src/hash.rs:51'], [], 'reads whole file then sha256_hex; product streams')
e(3983, 'every file below a directory', 'paths-files', 'copy', [T+'files.rs:51', T+'fixtures.rs:202'], ['DUP'], 'follows symlinked directories (Path::is_dir); walk() records a link as "-> target" instead; a link loop recurses forever')
e(3984, 'whether some file below a directory contains a text', 'paths-files', 'local', [], [], 'read errors count as not containing')
e(3985, 'snapshot of a directory tree (relative path to bytes)', 'paths-files', 'test', [T+'files.rs:23'], [], '')
e(3986, 'recursive walk filling a tree snapshot', 'paths-files', 'local', [T+'files.rs:23'], ['ERR'], 'an unreadable file or link becomes empty bytes / "-> " (unwrap_or_default), so two snapshots may compare equal while reads failed')
e(3987, 'modification times of every file below a directory', 'paths-files', 'delegate', [T+'files.rs:45'], [], 'calls tree(), reading every file\'s bytes, only to list the keys')
e(3988, 'file modification time set to the past', 'paths-files', 'test', [], ['LIT'], 'spawns `touch -t 202001010000`; std File::set_modified does it without a process')
e(3989, 'bounded wait for a condition in seconds', kind='delegate', same=[T+'process.rs:64'], note='seconds wrapper over process::poll')
# ---- fixtures.rs
e(3990, 'marker rule fixture (MARK in .txt)', PD, 'delegate', [T+'fixtures.rs:76'])
e(3991, 'pack fixture active under a condition holding the marker rule', PD)
e(3992, 'facts pack fixture (acme.mode, acme.kind)', PD)
e(3993, 'dependency ecosystem pack fixture (acmedeps)', PD, note='merge() is shallow: an extra key replaces a whole top-level section')
e(3994, 'pack fixture holding the marker rule', PD, 'delegate', [T+'fixtures.rs:24'])
e(3995, 'grep rule fixture with a case path from its globs', PD, 'test', [T+'gg.rs:133', T+'fixtures.rs:87'], [], 'picks the shortest filled glob')
e(3996, 'grep rule fixture with match and no_match cases', PD, 'test', [T+'gg.rs:133', T+'gg.rs:167'], ['DUP'], 'gg::grep_rule builds the same item (fixed description, **/*.txt, a.txt, no_match "fine\\n" instead of "nothing to see\\n"); file_case shape inlined')
e(3997, 'a path a glob matches', PD, 'local', [], [], 'naive fill: "{a,b}" or "[ab]" globs give paths no glob matches')
e(3998, 'on-demand capability fixture', PD, 'test', [T+'fixtures.rs:309'])
e(3999, 'policy fixture denying rm -r', PD, 'test', [T+'fixtures.rs:319'], ['DUP'], 'second rm-deny policy fixture beside no_rm_policy')
e(4000, 'role fixture of every file', PD)
e(4001, 'ignore action fixture for .gitignore', PD)
e(4002, 'setup fixture adding one ignore line', PD, 'delegate', [T+'fixtures.rs:130'])
e(4003, 'units pack fixture (unit.toml)', PD)
e(4004, 'directory made a unit (unit.toml written)', PD)
e(4005, 'entry of a status section by id (asserted)', 'report-status', 'delegate', [T+'report.rs:63'])
e(4006, 'whether status lists a pack as active', 'report-status', 'test', [], [], 'derives activeness from `active` and `why` fields of the JSON')
e(4007, 'bundled packs as pack dump shows them', 'packs-loading-model', 'test', [], [], 'forge pack dump result not checked for success; json() panics instead')
e(4008, 'fields of a bundled tool file', 'packs-loading-model')
e(4009, 'pinned version of a bundled tool', 'tool-resolution-provision')
e(4010, 'forge.yaml removing every bundled pack', 'documents-config', note='top-level pack = id without "/": restates the nested-pack id convention')
e(4011, 'executable named X below a directory', 'paths-files', 'copy', [T+'files.rs:23'], ['DUP'], 'another recursive walk; follows symlinked directories like files_below')
e(4012, 'executable of an installed bundled tool pin', 'tool-resolution-provision', 'copy', [T+'npm.rs:86', T+'uv.rs:28', 'crates/forge-tests/tests/forge/s05_norms_capabilities_setups/setups.rs:49', H + ':78'], ['DUP'], 'looks in read-only cache then shared; pinned_bun/pinned_uv look only in shared then download themselves')
e(4013, 'PATH of the sandbox with an extra directory first', TH, 'copy', [T+'project.rs:171', T+'pack_test.rs:164'], ['DUP'], 'sets PATH from scratch: a second on_path call (or an earlier p.env("PATH")) loses the first directory')
e(4014, 'policy fixture denying rm', PD, 'test', [T+'fixtures.rs:112'], ['DUP'])
e(4015, 'ty typecheck rule fixture', PD)
e(4016, 'committed applied project (Python shop)', TH, 'copy', [T+'fixtures.rs:368', T+'selector.rs:209'], ['DUP'], 'repeats ready()\'s commit init / apply / commit apply sequence with a uv lock first')
e(4017, 'TODO pack fixture', PD)
e(4018, 'committed applied project', TH, 'test', [T+'fixtures.rs:343', T+'selector.rs:209'])
e(4019, 'JSON of a file below the project root', kind='delegate', same=[T+'fixtures.rs:390'])
e(4020, 'JSON of a file', note='panics on read or parse failure')
e(4021, 'user level settings.json', 'hooks-session', 'copy', ['crates/forge-core/src/world/env.rs:170'], [], 'home/.claude only; product honours CLAUDE_CONFIG_DIR (not set by the sandbox)')
e(4022, 'strings at a dotted JSON path', 'documents-config', 'local', ['crates/forge-core/src/keypath.rs:171'], [], 'absent or non-array gives empty, hiding a typo in the path')
e(4023, 'Forge hook entries of a settings file', 'hooks-session', 'test', [T+'session.rs:339', HOOKS + ':149'], [], 'walks the same settings shape as Session::dispatch')
e(4024, 'hook event of a Forge hook wrapper command', 'hooks-session', 'copy', [T+'session.rs:455', HOOKS + ':122'], ['DUP'], 'needs "exec claude-forge hook " and keeps the whole rest; forge_hook_of needs no exec and keeps the first word')
e(4025, 'script of a sh -c wrapper command', 'hooks-session', 'test', [HOOKS + ':135'], [], 'inverse of the product wrapper format')
# ---- gg.rs
e(4026, 'first file named X on a PATH', 'tool-resolution-provision', 'copy', [T+'paths.rs:227', 'crates/forge-tests/tests/forge/s10_apply/entries.rs:292', 'crates/forge-app/src/exec.rs:112', 'crates/forge-tools/src/resolve.rs:436'], ['DUP'], 'is_file only (product checks the executable bit); searches base_path where find_on_path searches the process PATH')
e(4027, 'git\'s own binary (exec path, links resolved)', 'tool-resolution-provision', note='an unreadable --exec-path silently falls back to git_exe')
e(4028, 'version of a tool from its --version text', 'tool-resolution-provision', 'copy', ['crates/forge-tools/src/versions.rs:150', 'crates/forge-app/src/apply/ask.rs:23'], ['DUP'], 'same regex and padding as versions::version_in; agrees today')
e(4029, 'gg tool file fixture (git grep as linter)', PD, note='verified 99.0.0 literal')
e(4030, 'gg tool fixture with an out operation', PD)
e(4031, 'reader fixture with severity levels', PD)
e(4032, 'gg tool fixture found nowhere', PD)
e(4033, 'reader fixture of path:line:message', PD)
e(4034, 'reader fixture of whole lines', PD)
e(4035, 'rule fixture running a tool op', PD)
e(4036, 'grep rule fixture with match and no_match cases', PD, 'copy', [T+'fixtures.rs:87'], ['DUP'], 'same item as grep_rule_at(..., ["**/*.txt"], "a.txt", ...) except the no_match text')
e(4037, 'rule fixture running a shell action', PD)
e(4038, 'script reporting a BROKEN text file first', PD, 'test', [T+'gg.rs:158'], [], 'BROKEN grep written again beside CLEAN_SHELL')
e(4039, 'rule test case of one file', PD, 'test', [T+'fixtures.rs:92'])
e(4040, 'project with pack t running gg lint', PD, note='"t" and "no-todo" literals restate fixtures::RULE ("t/no-todo")')
# ---- http.rs
e(4041, 'value of a request header', TH, 'local')
e(4042, 'HTTP 200 reply', TH, 'local')
e(4043, 'HTTP reply with a status and no body', TH, 'local')
e(4044, 'loopback HTTP server recording requests', note='thread per connection; write errors ignored')
e(4045, 'loopback server of the files below a directory', note='no ".." check (upstream has one): GET /../x reads outside root')
e(4046, 'requests a loopback server got')
e(4047, 'paths requested of a loopback server', kind='delegate', same=[T+'http.rs:108'])
e(4048, 'HTTP/1.1 reply written to a stream', kind='local')
e(4049, 'HTTP request read from a stream', kind='local', rules=['DUP'], note='user_agent field duplicates headers["user-agent"] (lowercased value)')
e(4050, 'release mirror URL of the test process')
e(4051, 'npm registry face of the release mirror')
e(4052, 'package manager variables sending downloads through the mirror', note='UV_DEFAULT_INDEX value rebuilt by uv::pypi_mirror')
e(4053, 'release mirror configuration file (downloads.yaml)', 'documents-config', 'copy', ['crates/forge-core/src/world/http.rs:125', H + ':299'], [], 'writes the format product reads; mirror value unquoted')
e(4054, 'upstream file fetched once into the shared cache', note='every 4xx (403/429 rate limits included) is cached forever as `status`')
e(4055, 'mirror reply to a request (index links rewritten)')
# ---- lib.rs
e(4056, 'object with fields set over it (shallow merge)', 'documents-config', 'local', [], [], 'shallow; product config merge (forge-tools config/mod.rs:270) is deep: a different concept')
# ---- lsp.rs
e(4057, 'LSP client of a Forge command')
e(4058, 'one Content-Length framed message read', 'servers', 'copy', ['crates/forge-services/src/rpc.rs:23', 'crates/forge-services/src/rpc.rs:50'], ['DUP'], 'case-sensitive "Content-Length:", stops at a blank line before any header, a non-JSON body ends the stream (product: null)')
e(4059, 'one Content-Length framed message written', 'servers', 'copy', ['crates/forge-services/src/rpc.rs:55'], ['DUP'], 'agrees')
e(4060, 'LSP notification sent', 'servers')
e(4061, 'LSP request answered within a wait', 'servers', note='a server-to-client request (id and method) is dropped: neither returned nor kept nor answered')
e(4062, 'LSP initialize handshake', 'servers', rules=['LIT'], note='120 s literal')
e(4063, 'LSP client process killed on drop', 'servers')
# ---- npm.rs
e(4064, 'asset key of this machine in a tool pin', 'tool-resolution-provision', 'copy', [T+'uv.rs:17', 'crates/forge-tools/src/provision.rs:45', 'crates/forge-core/src/platform.rs:75'], ['DUP'], 'no musl key: on musl Linux product picks Linux-x86_64-musl, the harness Linux-x86_64 (glibc bun)')
e(4065, 'release pin of a bundled tool (version, url, file, sha256)', 'tool-resolution-provision', 'copy', [T+'uv.rs:31', 'crates/forge-tools/src/provision.rs:507'], ['DUP'], '{version} template filled by hand; pinned_uv repeats it inline')
e(4066, 'command run that must succeed', kind='local', same=[T+'uv.rs:122', T+'run.rs:212'], rules=['DUP'], note='third run-and-assert helper beside Run::success and uv.rs inline asserts')
e(4067, 'pinned release unpacked into a directory once', 'tool-resolution-provision', 'copy', [T+'uv.rs:54', 'crates/forge-core/src/archive.rs:55'], ['DUP'], 'unzip, rename-into-place; uv::download same pattern with tar')
e(4068, 'executable of the pinned Bun', 'tool-resolution-provision', 'copy', [T+'uv.rs:28', T+'fixtures.rs:220'], ['DUP'], 'ignores FORGE_TEST_TOOL_CACHE (read-only cache): downloads again on CI where installed_pin finds it')
e(4069, 'project npm tools installed with the pinned Bun', 'tool-resolution-provision')
# ---- pack.rs
e(4070, 'pack builder with id and description', PD)
e(4071, 'id of a pack builder', PD, 'dead', [], ['DEAD'], 'no caller in src or tests')
e(4072, 'pack.yaml field set', PD)
e(4073, 'pack when condition set', PD, 'delegate', [T+'pack.rs:43'])
e(4074, 'pack norm appended', PD, 'delegate', [T+'pack.rs:59'])
e(4075, 'pack norm appended whole', PD, 'test', [], ['ERR'], 'a norms field set to a non-array by field() is silently left as is')
e(4076, 'pack file placed at a relative path', PD, note='Doc::from dedents and trims the text (Project::file writes it as is)')
for i, d in [(4077, 'rules'), (4078, 'policies'), (4079, 'capabilities'), (4080, 'catalogues'), (4081, 'roles'), (4082, 'tools'), (4083, 'commands'), (4084, 'setups'), (4085, 'data')]:
    e(i, 'pack item file path of a kind (%s/)' % d, PD, 'delegate', [LAYOUT], [], 'restates the pack layout directories the loader owns')
e(4086, 'pack ecosystem.yaml', PD, 'delegate', [T+'pack.rs:68'])
e(4087, 'child pack added', PD)
e(4088, 'pack tree written below a packs directory', PD, 'delegate', [T+'pack.rs:138'])
e(4089, 'files of a pack tree by path', PD)
e(4090, 'pack item files written without pack.yaml', PD)
e(4091, 'file written with its directories', 'paths-files', 'local', [], [], '')
# ---- pack_test.rs
e(4092, 'trial name of a pack test case', 'tests', 'test', ['crates/forge-app/src/pack/test.rs:28'])
e(4093, 'pack test cases as trials', 'tests', 'test', ['crates/forge-app/src/pack/rules.rs:55', 'crates/forge-app/src/pack/catalogue.rs:36', 'crates/forge-tools/src/audit.rs:74'], ['DUP'], 'counts only value.tests.match/no_match: rule `fails` cases and catalogue cases (tests is a list) never become trials')
e(4094, 'entries of a JSON object', kind='local')
e(4095, 'background pack test run started')
e(4096, 'outcome of a pack test case', 'tests', 'test', [], ['ERR'], 'an unreadable run.json becomes Null ("exit null")')
e(4097, 'pack test run ensured', 'tests', 'delegate', [T+'pack_test.rs:151'])
e(4098, 'trial name of a pack test line', 'tests')
e(4099, 'result file of an item', kind='local')
e(4100, 'lock of the pack test results', kind='local', rules=['ERR'], note='failure to create gives None: ensure then runs without the lock')
e(4101, 'pack test results lock when idle')
e(4102, 'pack test results written once per build', 'tests', 'test', [T+'paths.rs:177', T+'uv.rs:107'], ['ERR', 'SIZE', 'DUP'], 'runs, parses, writes and prunes in one 46-line fn; tmp-dir creation failure returns silently; age pruning duplicates clear_old_runs')
e(4103, 'result directory key of this build')
# ---- paths.rs
e(4104, 'workspace root')
e(4105, 'non-empty environment variable', kind='local')
e(4106, 'target directory', note='relative CARGO_TARGET_DIR joined to the workspace root; cargo resolves it from the working directory')
e(4107, 'profile directory of this test executable', kind='local')
e(4108, 'path of the binary under test', rules=['DOC'], note='module table says default <target>/debug/claude-forge; code uses <target>/forge-test/claude-forge')
e(4109, 'binary under test or why it cannot run', note='message restates the build command and profile')
e(4110, 'binary under test (panicking)', kind='delegate', same=[T+'paths.rs:70'])
e(4111, 'shared writable test cache')
e(4112, 'Forge cache root inside the shared cache', 'state-cache', 'copy', [H + ':122'], [], '$XDG_CACHE_HOME/forge restated')
e(4113, 'read-only tool cache of the tests')
e(4114, 'directory of test runs')
e(4115, 'this test run\'s directory (shared-locked)')
e(4116, 'whether a file handle and a path are one file', kind='local')
e(4117, 'whether a file handle and a path are one file (non-unix)', kind='dead', rules=['DEAD'], note='crate is unix-only (std::os::unix used unconditionally elsewhere)')
e(4118, 'old test runs and test projects removed', 'state-cache', 'test', [T+'pack_test.rs:199', H + ':222'], ['DUP'], 'second age-based pruning loop; test-projects path restated')
e(4119, 'PATH Forge and git run with')
e(4120, 'machine PATH')
e(4121, 'machine docker configuration directory')
e(4122, 'first file named X on a PATH', 'tool-resolution-provision', 'copy', [T+'gg.rs:17', 'crates/forge-app/src/exec.rs:112'], ['DUP'], 'process PATH; is_file only')
e(4123, 'variables passed through to Forge')
# ---- process.rs
e(4124, 'signal name', kind='local')
e(4125, 'signal sent to a process')
e(4126, 'whether a process exists')
e(4127, 'process id as a rustix Pid', kind='local')
e(4128, 'bounded wait for a condition', note='doc says "the one wait of the harness"; Lsp, ask_socket, Terminal::press and pack-test lock wait otherwise')
e(4129, 'text of a captured buffer', kind='local')
e(4130, 'reader thread filling a buffer')
e(4131, 'reader threads drained', note='2 s literal')
e(4132, 'background process started with captured output')
e(4133, 'process id of a running command', rules=['VIS'], note='pub, used only by Running::signal')
e(4134, 'stdout so far of a running command', rules=['VIS'], note='pub, used only inside Running')
e(4135, 'stderr so far of a running command', rules=['VIS'], note='pub, used only inside Running')
e(4136, 'whether a running command is still running')
e(4137, 'whether a running command ended within a wait', kind='delegate', same=[T+'process.rs:64'])
e(4138, 'wait for a condition on a running command', rules=['VIS'], note='pub, used only by wait_for_file')
e(4139, 'wait for a file to appear', kind='delegate', same=[T+'process.rs:174'])
e(4140, 'signal sent to a running command')
e(4141, 'SIGINT sent to a running command', kind='dead', rules=['DEAD'], note='no caller')
e(4142, 'SIGTERM sent to a running command', kind='delegate', same=[T+'process.rs:195'], rules=['VIS'], note='used only by Served::stop')
e(4143, 'running command finished within the default wait', kind='delegate', same=[T+'process.rs:221'])
e(4144, 'running command finished within a wait')
e(4145, 'running command killed', rules=['VIS'], note='used only by Served::stop; code -1 when wait fails')
e(4146, 'running command killed on drop', kind='local')
# ---- project.rs
e(4147, 'default project', kind='delegate', same=[T+'project.rs:57'])
e(4148, 'new git project in a sandbox')
e(4149, 'sandbox without git', rules=['DUP'], same=[T+'state.rs:77'], note='writes the mirror config at config/forge, which state::config_root restates')
e(4150, 'project root')
e(4151, 'path below the project root')
e(4152, 'sandbox HOME')
e(4153, 'user level directory (~/.claude)', 'hooks-session', 'copy', ['crates/forge-core/src/world/env.rs:170'], [], 'ignores CLAUDE_CONFIG_DIR')
e(4154, 'Forge state root of the sandbox', 'state-cache', 'copy', [H + ':127'], [], '$XDG_STATE_HOME/forge restated')
e(4155, 'Forge cache root of the sandbox', 'state-cache', 'copy', [H + ':122', T+'paths.rs:107'], [], '')
e(4156, 'sandbox temp dir')
e(4157, 'session environment file')
e(4158, 'sandbox bin directory')
e(4159, 'sandbox root')
e(4160, 'XDG cache home of the sandbox', kind='local')
e(4161, 'project with a private cache', note='Cell<bool> meaning (DR4 shape)')
e(4162, 'variable set for every later run')
e(4163, 'environment every sandbox process starts from', 'test-harness', 'test', [T+'fixtures.rs:236', T+'pack_test.rs:164'], ['DUP'], 'PATH composition sandbox_bin:base_path also built in on_path and pack_test::ensure')
e(4164, 'file written below the project root', note='text as is; Pack::file dedents the same text')
e(4165, 'YAML document written', kind='delegate', same=[T+'project.rs:202'])
e(4166, 'file or directory removed')
e(4167, 'content of a project file')
e(4168, 'whether a project file exists')
e(4169, 'forge.yaml written', 'documents-config', 'delegate', [T+'project.rs:208'])
e(4170, 'personal file written', 'documents-config', 'delegate', [T+'project.rs:208'], [], '.forge/personal/forge.yaml path restated')
e(4171, 'project pack written', PD, 'delegate', [T+'pack.rs:130'])
e(4172, 'pack written below any directory', PD, 'delegate', [T+'pack.rs:130'])
e(4173, 'project items written into .forge/', PD, 'local', [], ['NAME'], 'a Pack::new("") used as a bag of items')
for i, k in [(4174, 'rule'), (4175, 'policy'), (4176, 'capability'), (4177, 'setup'), (4178, 'role'), (4179, 'command model'), (4180, 'data')]:
    e(i, 'project %s file written' % k, PD, 'delegate', [T+'project.rs:254'])
e(4181, 'assertion a file contains a text')
e(4182, 'assertion a file lacks a text')
e(4183, 'assertion a file equals a text')
e(4184, 'assertion a file exists')
e(4185, 'assertion a file is absent')
e(4186, 'git run in the project')
e(4187, 'paths staged')
e(4188, 'everything staged', kind='delegate', same=[T+'project.rs:338'])
e(4189, 'commit of everything', rules=['DUP'], same=[T+'project.rs:370'], note='git commit args repeated in commit_staged')
e(4190, 'commit of what is staged', kind='copy', same=[T+'project.rs:363'], rules=['DUP'], note='same git commit argument list as commit')
e(4191, 'branch created and switched to')
e(4192, 'run with an unreadable git index')
e(4193, 'index restored on drop', kind='local', rules=['ERR'], note='restore failure ignored')
e(4194, 'HEAD hash')
e(4195, 'claude-forge run in the project', kind='delegate', same=[T+'project.rs:414'])
e(4196, 'claude-forge command of the project', kind='delegate', same=[T+'project.rs:420'])
e(4197, 'any program command of the project', kind='delegate', same=[T+'run.rs:34'])
e(4198, 'forge apply --yes (must succeed)')
e(4199, 'forge apply --user --yes (must succeed)')
e(4200, 'forge check --json (must run)', note='asserts exit 0|1; check_all/check_changed assert nothing')
e(4201, 'forge check --all --json')
e(4202, 'forge check --changed --json')
e(4203, 'forge pack test --json of ids')
e(4204, 'forge status --json (must succeed)')
e(4205, 'notes recorded so far, then cleared', 'notes-text-output')
e(4206, 'assertion a note of a kind was recorded', 'notes-text-output', 'test', [T+'report.rs:10', T+'state.rs:190'], ['DUP'])
e(4207, 'session of the project', 'hooks-session', 'delegate', [T+'session.rs:58'])
e(4208, 'link to the binary under test', kind='local')
e(4209, 'copy of the binary under test (non-unix)', kind='dead', rules=['DEAD'], note='crate is unix-only')
# ---- record.rs
e(4210, 'entries of a record file', 'apply-writing', 'copy', ['crates/forge-apply/src/record.rs:406'], ['DUP', 'DR9'], 'line reader: only \\" unescaped (\\\\ stays doubled), arrays/inline tables kept as raw text')
e(4211, 'entries of one record table', 'apply-writing', 'delegate', [T+'record.rs:14'])
e(4212, 'owned files a record lists', 'apply-writing', 'delegate', [T+'record.rs:34'])
e(4213, 'Forge version pinned in the project lock', 'apply-writing', 'delegate', [T+'record.rs:54'])
e(4214, 'Forge version pinned in a lock', 'apply-writing', 'copy', ['crates/forge-launcher/src/pin.rs:64'], [], 'replaces the first "forge = " line anywhere (product requires the first key); inserts at top when absent')
# ---- release.rs
e(4215, 'platform triple of Forge\'s release archive', 'tool-resolution-provision', 'copy', ['crates/forge-core/src/platform.rs:65'], ['DUP'], 'agrees (Linux always musl)')
e(4216, 'version of the binary under test')
e(4217, 'local release directory with SHA256SUMS', note='good_sums: bool')
e(4218, 'cached Forge release path', 'state-cache', 'copy', [H + ':88'], [], '<cache>/bin/forge-<version> restated')
e(4219, 'launcher stub written')
e(4220, 'whether a run is a launcher stub\'s')
e(4221, 'program run with extra variables in a directory', kind='delegate', same=[T+'run.rs:102'])
e(4222, 'file made executable', kind='local')
# ---- report.rs
e(4223, 'texts of a report\'s notes of a kind', 'notes-text-output', 'test', [T+'state.rs:190', T+'run.rs:353'], ['DUP'], 'notes filtered by kind in three helpers')
e(4224, 'assertion one note about a rule')
e(4225, 'assertion a note starts with a prefix', kind='delegate', same=[T+'report.rs:10'])
e(4226, 'findings of a rule as tuples', 'report-status', 'test', [T+'run.rs:385', T+'run.rs:394'])
e(4227, 'assertion a section contains a text')
e(4228, 'assertion a section lacks a text')
e(4229, 'entry of a report section by id', 'report-status')
e(4230, 'first object with an id anywhere below a value', 'report-status', note='deep variant of entry()')
# ---- run.rs
e(4231, 'command of a project', note='struct named Forge for any program (git, tar, uv, sh)')
for i, c in [(4232, 'argument appended'), (4233, 'arguments appended'), (4234, 'variable set for one run'), (4235, 'variable removed for one run'), (4236, 'variables set or removed in order'), (4238, 'stdin bytes of a run'), (4239, 'working directory below the root'), (4240, 'absolute working directory'), (4241, 'binary invoked as forge')]:
    e(i, 'command builder: ' + c)
e(4237, 'run as from an agent (CLAUDECODE=1)', 'hooks-session', 'test', ['crates/forge-core/src/world/env.rs:134'])
e(4242, 'command run and waited for', kind='delegate', same=[T+'run.rs:150'])
e(4243, 'command started in the background', kind='delegate', same=[T+'process.rs:125'])
e(4244, 'command started under a pseudo-terminal', kind='delegate', same=[T+'terminal.rs:41'])
e(4245, 'command line as shown', kind='local')
e(4246, 'environment of one command')
e(4247, 'process of a command')
e(4248, 'process run with captured output')
e(4249, 'exit code of an ended process (128 + signal)', TH, 'test', [T+'terminal.rs:215'], ['DUP'], 'terminal::finish reports a signal death differently (portable_pty code)')
e(4250, 'exit code of an ended process (non-unix)', kind='dead', rules=['DEAD'], note='crate is unix-only')
e(4251, 'run shown in failures', kind='local')
e(4252, 'run assertion failure', kind='local')
e(4253, 'assertion exit 0', kind='delegate', same=[T+'run.rs:218'])
e(4254, 'assertion of the exit code')
for i, c in [(4255, 'stdout contains a text'), (4256, 'stdout lacks a text'), (4257, 'stderr contains a text'), (4258, 'stderr lacks a text')]:
    e(i, 'assertion ' + c)
e(4259, 'assertion stdout is empty', rules=['DOC'], note='whitespace-only counts as empty')
e(4260, 'assertion stderr is empty', note='whitespace-only counts as empty')
e(4261, 'assertion every stderr line has the forge: prefix', 'notes-text-output')
e(4262, 'stdout as one JSON value')
e(4263, 'stdout as JSON lines', kind='delegate', same=[T+'run.rs:419'])
e(4264, 'load issues of a pack validate run', 'packs-loading-model')
e(4265, 'findings of a report', 'report-status', 'delegate', [T+'run.rs:414'])
e(4266, 'notes of a report', 'notes-text-output', 'delegate', [T+'run.rs:414'])
e(4267, 'findings of a rule', 'report-status')
e(4268, 'assertion a finding of a rule', 'report-status')
e(4269, 'assertion a finding of a rule at a path', 'report-status')
e(4270, 'assertion no finding of a rule', 'report-status')
e(4271, 'assertion a note of a kind containing a text', 'notes-text-output', 'test', [T+'report.rs:10'], ['DUP'])
e(4272, 'assertion a rule ran', 'report-status')
e(4273, 'assertion a rule did not run', 'report-status')
e(4274, 'stdout and stderr together')
e(4275, 'sorted finding paths of a rule', 'report-status', 'test', [T+'report.rs:35'])
e(4276, 'finding messages of a rule', 'report-status', 'test', [T+'report.rs:35'])
e(4277, 'assertion every pack test case of an item passed', 'tests')
e(4278, 'array at a key of a JSON value')
e(4279, 'JSON lines parsed', rules=['DOC'], note='doc says "or one JSON array": a pretty-printed array fails, a one-line array gives one value, not its items')
# ---- selector.rs
e(4280, 'field of the shipped selector configuration', 'capabilities', 'copy', ['crates/forge-capabilities/src/config.rs:78'], ['DUP', 'DR9'], 'second reader of selector.yaml: top-level line match, a trailing "# comment" stays in the value')
e(4281, 'path of the shipped selector configuration', 'capabilities', 'test', [], ['VIS'], 'pub, used only by shipped(); reads a product crate\'s source file, not the binary')
e(4282, 'scripted value of a statement', 'capabilities')
e(4283, 'loopback selector reply to a call', 'capabilities')
e(4284, 'selector shown', kind='local')
e(4285, 'loopback selector started', 'capabilities')
e(4286, 'selector script changed', kind='local')
e(4287, 'statement answered for matching requests', 'capabilities')
e(4288, 'statement answered for every call', 'capabilities')
e(4289, 'statement left out of every answer', 'capabilities')
e(4290, 'selector answering a status', 'capabilities')
e(4291, 'selector answering a body', 'capabilities')
e(4292, 'requests the selector got', 'capabilities', 'delegate', [T+'http.rs:108'], ['VIS'], 'pub, used only by calls()')
e(4293, 'selector call bodies', 'capabilities')
e(4294, 'the one selector call', 'capabilities')
e(4295, 'project pointed at the loopback selector', 'capabilities', 'test', [], ['LIT'], 'timeout 3000 ms literal')
e(4296, 'consent to the loopback selector', 'capabilities')
e(4297, 'committed applied project with selector consent', 'capabilities', 'copy', [T+'fixtures.rs:368'], ['DUP'], 'ready() sequence plus bundled_off and consent')
e(4298, 'selector configuration file written', 'capabilities', 'test', ['crates/forge-capabilities/src/config.rs:78'])
e(4299, 'decision lines of the capability log', 'capabilities', 'copy', ['crates/forge-capabilities/src/log.rs:97', 'crates/forge-capabilities/src/log.rs:44'], ['DUP', 'DR9'], 'second reader of the log format; agrees')
# ---- serve.rs
e(4300, 'forge serve started for one test', 'servers')
e(4301, 'process of a served command', 'servers', 'delegate', [T+'process.rs:115'])
e(4302, 'whether the server ended within a wait', 'servers', 'delegate', [T+'process.rs:168'])
e(4303, 'type service socket answering', 'servers', 'test', [T+'state.rs:83'])
e(4304, 'server stopped (TERM then KILL)', 'servers', 'test', [], ['LIT'], '10 s literal')
e(4305, 'JSON line exchange on a Unix socket', 'servers', 'copy', ['crates/forge-services/src/socket.rs:105'], [], 'START_SECS (a start wait) reused as the per-answer read timeout')
# ---- session.rs
e(4306, 'session with a fresh id')
e(4307, 'session with a cold cache', 'state-cache', 'copy', [T+'state.rs:101'], ['DUP'], 'private_cache + remove FORGE_TOOL_CACHE, as Project::cold')
e(4308, 'session id')
e(4309, 'session under another id')
e(4310, 'session at the user level', note='user_level: bool')
e(4311, 'unattended session (CLAUDE_CODE_ENTRYPOINT=sdk-cli)', 'hooks-session')
e(4312, 'session permission mode', 'hooks-session')
e(4313, 'session variable set')
e(4314, 'session variable removed')
e(4315, 'session as a subagent', 'hooks-session')
e(4316, 'tool call with a fresh tool_use_id', 'hooks-session')
e(4317, 'tool call without id', 'hooks-session')
e(4318, 'Bash tool call', 'hooks-session', 'delegate', [T+'session.rs:131'])
e(4319, 'Write tool call', 'hooks-session', 'delegate', [T+'session.rs:131'])
e(4320, 'Edit tool call', 'hooks-session', 'delegate', [T+'session.rs:131'])
e(4321, 'Read tool call', 'hooks-session', 'delegate', [T+'session.rs:131'])
e(4322, 'absolute path of a project path', kind='local')
e(4323, 'SessionStart hook', 'hooks-session', 'test', [], ['ERR'], 'env file write error ignored (let _)')
for i, c in [(4324, 'UserPromptSubmit hook'), (4325, 'PreToolUse hook'), (4326, 'PostToolUse hook'), (4328, 'post-tool-types hook'), (4329, 'PostToolBatch hook'), (4330, 'Stop hook'), (4331, 'Stop hook continuing a block'), (4332, 'PermissionRequest hook'), (4333, 'SubagentStart hook'), (4334, 'SubagentStop hook'), (4335, 'Notification hook'), (4336, 'SessionEnd hook'), (4337, 'trigger hook')]:
    e(i, c, 'hooks-session', 'delegate', [T+'session.rs:255'])
e(4327, 'PostToolUseFailure hook', 'hooks-session', 'test', [T+'session.rs:466'])
e(4338, 'hook of a Claude Code event', 'hooks-session', 'delegate', [T+'session.rs:290'])
e(4339, 'hook input JSON of an event', 'hooks-session', 'test', [WIRE + ':208'], [], 'writer of what wire::parse reads')
e(4340, 'transcript path of the session', 'hooks-session')
e(4341, 'transcript written', 'hooks-session')
e(4342, 'hook run with exact stdin', 'hooks-session')
e(4343, 'hooks run at the same moment', 'hooks-session', 'test', [], ['VIS'], 'pub, used only by post_tools_at_once')
e(4344, 'PostToolUse hooks run at the same moment', 'hooks-session', 'delegate', [T+'session.rs:297'])
e(4345, 'Claude Code dispatch of an event to Forge hook entries', 'hooks-session', 'test', [T+'fixtures.rs:437'], [], 'walks settings like forge_entries; panics on non-JSON settings')
e(4346, 'dispatch of a tool call event', 'hooks-session', 'delegate', [T+'session.rs:339'])
e(4347, 'hook process of the session', 'hooks-session')
e(4348, 'command line as the agent\'s Bash runs it', 'hooks-session', 'test', [T+'session.rs:421'], ['DUP'], 'sources CLAUDE_ENV_FILE, sets CLAUDE_PROJECT_DIR/CLAUDE_ENV_FILE')
e(4349, 'Write carried through the hooks', 'hooks-session')
e(4350, 'Bash command carried through the hooks', 'hooks-session', 'copy', [T+'session.rs:392'], ['DUP'], 'runs /bin/sh -c without sourcing the env file SessionStart exported; agent_bash sources it')
e(4351, 'added context of responses joined', 'hooks-session', 'test', ['crates/forge-tests/tests/forge/s05_norms_capabilities_setups/norms.rs:36'])
e(4352, 'whether a settings matcher matches a tool', 'hooks-session', 'test', [HOOKS + ':100'], [], 'Claude Code matcher semantics (absent, "", * match all; else anchored regex)')
e(4353, 'hook event of a Forge hook wrapper command', 'hooks-session', 'copy', [T+'fixtures.rs:467', HOOKS + ':122'], ['DUP'], 'matches "claude-forge hook " without exec and keeps the first word; hook_event_of keeps the whole rest')
e(4354, 'tool call fields of a hook input', 'hooks-session', 'local')
e(4355, 'hook response shown', kind='local')
e(4356, 'hook response assertion failure', kind='local')
e(4357, 'hook stdout as JSON', 'hooks-session')
e(4358, 'hookSpecificOutput field', 'hooks-session', 'local', [WIRE + ':253'])
e(4359, 'hookSpecificOutput text field', 'hooks-session', 'local', [WIRE + ':253'])
for i, c in [(4360, 'permissionDecision of a response'), (4361, 'permissionDecisionReason of a response'), (4362, 'updatedInput of a response'), (4363, 'additionalContext of a response'), (4364, 'systemMessage of a response'), (4365, 'subagent block reason of a response'), (4366, 'permission request verdict of a response'), (4367, 'terminalSequence of a response')]:
    e(i, c, 'hooks-session', 'test', [WIRE + ':253'])
e(4368, 'assertion a hook has no opinion', 'hooks-session')
e(4369, 'assertion of a permission decision', 'hooks-session', 'local')
e(4370, 'assertion a deny', 'hooks-session', 'delegate', [T+'session.rs:571'])
e(4371, 'assertion an ask', 'hooks-session', 'delegate', [T+'session.rs:571'])
e(4372, 'assertion an allow', 'hooks-session')
e(4373, 'assertion neither deny nor ask', 'hooks-session')
e(4374, 'assertion added context contains a text', 'hooks-session')
e(4375, 'assertion context lacks a text', 'hooks-session')
e(4376, 'assertion a Stop block', 'hooks-session', 'delegate', [T+'session.rs:616'], ['NAME'], 'is has_context: a Stop block and plain context render the same, so it cannot tell them apart')
e(4377, 'assertion a subagent block', 'hooks-session')
e(4378, 'assertion a message for the person', 'hooks-session')
e(4379, 'assertion a wake', 'hooks-session', 'test', [WIRE + ':45'], ['LIT'], 'exit 2 restates WAKE_EXIT')
e(4380, 'assertion the hook exited 0', 'hooks-session', 'local')
# ---- state.rs
e(4381, 'repo id of a repository root', 'state-cache', 'copy', [H + ':28', H + ':33', 'crates/forge-services/src/socket.rs:22'], ['DUP'], 'hashes display() string (product: encoded bytes) and falls back to the unresolved path when canonicalize fails (product errors)')
e(4382, 'repo id of the project', 'state-cache', 'delegate', [T+'state.rs:16'])
e(4383, 'repository state directory', 'state-cache', 'copy', [H + ':229'])
e(4384, 'machine record path', 'state-cache', 'copy', [H + ':249'])
e(4385, 'session store directory', 'state-cache', 'copy', [H + ':264'])
e(4386, 'user-level session store directory', 'state-cache', 'copy', [H + ':264'])
e(4387, 'rule state directory', 'state-cache', 'copy', ['crates/forge-check/src/run.rs:205'], [], 'product decides it in forge-check, not Home')
e(4388, 'capability log path', 'state-cache', 'copy', [H + ':269'], ['VIS'], 'pub, used only by capability_log')
e(4389, 'capability log text', 'state-cache', note='absent or unreadable gives empty')
e(4390, 'facts directory', 'state-cache', 'copy', [H + ':279'])
e(4391, 'selector consent directory', 'state-cache', 'copy', [H + ':289'])
e(4392, 'config root of the sandbox', 'state-cache', 'copy', [H + ':116', T+'project.rs:78'], ['DUP'], 'config/forge also hard-coded in Project::without_git')
e(4393, 'type service socket of the repository', 'servers', 'copy', [H + ':212', 'crates/forge-services/src/socket.rs:22'], [], 'long-path fallback takes ANY forge-<16hex>.sock in TMPDIR, not the hash of this repo\'s socket path')
e(4394, 'command with a cold cache', 'state-cache', 'test', [T+'session.rs:76'], ['DUP'])
e(4395, 'forge pack validate --json run', 'packs-loading-model')
e(4396, 'load issues that make validate exit 1', 'packs-loading-model', 'test', [], ['VIS'], 'pub, no test calls it directly')
e(4397, 'assertion a load issue in a file saying a text', 'packs-loading-model', 'dead', [], ['DEAD'], 'no caller in src or tests')
e(4398, 'assertion a load issue at a pointer', 'packs-loading-model')
e(4399, 'assertion a load issue saying a text', 'packs-loading-model')
e(4400, 'assertion the packs load', 'packs-loading-model')
e(4401, 'forge status as text (must succeed)', 'report-status')
e(4402, 'forge explain --json (must succeed)', 'report-status')
e(4403, 'notes of a kind recorded so far', 'notes-text-output', 'test', [T+'report.rs:10'], ['DUP'])
e(4404, 'texts of every note recorded so far', 'notes-text-output')
# ---- terminal.rs
e(4405, 'process started under a pseudo-terminal', rules=['LIT'], note='50x200 size literal, restated in screen()')
e(4406, 'terminal transcript cleaned', rules=['VIS'], note='pub, used only inside Terminal')
e(4407, 'whether the terminal process runs', kind='local')
e(4408, 'text consumed after the cursor', kind='local')
e(4409, 'wait for a text in the transcript', same=[T+'terminal.rs:130'], rules=['DUP'], note='same poll/gone/panic loop as expect_screen')
e(4410, 'terminal screen contents', kind='copy', same=[T+'terminal.rs:49'], rules=['DUP', 'LIT'], note='rows/cols restated as MIN+49 / MIN+199: must match start()\'s 50x200 by hand')
e(4411, 'wait for a text on the screen', kind='copy', same=[T+'terminal.rs:98'], rules=['DUP'])
e(4412, 'keys pressed', rules=['LIT'], note='40 ms sleep per key')
e(4413, 'text typed into the terminal')
e(4414, 'line typed into the terminal', kind='dead', rules=['DEAD'], note='only callers are answer/answer_each, themselves uncalled')
e(4415, 'question answered', kind='dead', rules=['DEAD'], note='no caller')
e(4416, 'every question answered until the end', kind='dead', rules=['DEAD'], note='no caller')
e(4417, 'Ctrl-C typed', kind='dead', rules=['DEAD'], note='no caller')
e(4418, 'terminal process finished', rules=['DUP'], same=[T+'run.rs:173'], note='exit code from portable_pty (signal death is not 128+signal)')
e(4419, 'terminal process killed on drop', kind='local')
e(4420, 'bytes of a key', kind='local')
e(4421, 'terminal escape sequences removed', 'notes-text-output', 'copy', ['crates/forge-tools/src/output.rs:8'], ['DUP'], 'CSI parameter class [0-9;?<=>] lacks ":" (product [0-?]); also normalises CR')
# ---- uv.rs
e(4422, 'asset key of this machine in a tool pin', 'tool-resolution-provision', 'copy', [T+'npm.rs:29', 'crates/forge-tools/src/provision.rs:45'], ['DUP'], 'identical to npm::asset_key; no musl key')
e(4423, 'executable of the pinned uv', 'tool-resolution-provision', 'copy', [T+'npm.rs:86', T+'npm.rs:42', T+'fixtures.rs:220', 'crates/forge-tests/tests/forge/s05_norms_capabilities_setups/setups.rs:49'], ['DUP'], 'pin read inline (npm has pin()); ignores FORGE_TEST_TOOL_CACHE')
e(4424, 'pinned release unpacked into a directory once', 'tool-resolution-provision', 'copy', [T+'npm.rs:67', 'crates/forge-core/src/archive.rs:55'], ['DUP'], 'tar --strip-components=1 vs npm unzip+move')
e(4425, 'pinned uv command in the project', 'tool-resolution-provision', 'test', [T+'uv.rs:107', T+'uv.rs:129', T+'pack_test.rs:167'], ['DUP'], 'UV_PYTHON_INSTALL_DIR/UV_CACHE_DIR/UV_PYTHON_PREFERENCE set again in tool_bin, python312 (twice) and pack_test::ensure')
e(4426, 'uv project fixture declaring six', PD)
e(4427, 'executables of a PyPI tool installed by uv', 'tool-resolution-provision', 'test', [T+'uv.rs:72'], ['DUP'], 'raw Command: inherits the developer\'s whole environment, unlike the sandbox env of Project::uv')
e(4428, 'interpreter of the managed Python 3.12', 'tool-resolution-provision', 'test', [T+'uv.rs:72'], ['DUP'], 'raw Command with the uv env built twice (find and install); inherits the developer\'s environment')
e(4429, 'PyPI index of the mirror', 'tool-resolution-provision', 'copy', [T+'http.rs:183'], ['DUP'], 'same value as package_mirrors\' UV_DEFAULT_INDEX')
# ---- yaml.rs
e(4430, 'text of a YAML document')
e(4431, 'YAML document from text (dedented)', kind='delegate', same=[T+'yaml.rs:36'])
e(4432, 'YAML document from text (dedented)', kind='delegate', same=[T+'yaml.rs:36'])
e(4433, 'YAML document from a JSON value', kind='delegate', same=[T+'yaml.rs:51'])
e(4434, 'text with its common indentation removed', note='also trims trailing whitespace and a leading newline; applied to every Pack::file, YAML or not')
e(4435, 'JSON value written as YAML')
# ---- tests/packs/main.rs
e(5622, 'pack test cases as libtest trials', 'tests', 'glue', [T+'pack_test.rs:49'], ['DOC'], 'doc says cases of "every loaded rule, policy and capability"; pack test runs rules, policies and catalogues')

rows = list(csv.DictReader(open(INV + '/lists/h17.tsv'), delimiter='\t'))
out = []
for r in rows:
    i = int(r['id'])
    c, fam, kind, same, rules, note = E[i]
    out.append(json.dumps({'id': i, 'label': r['label'], 'file': r['file'], 'line': int(r['line']), 'concept': c,
                           'family': fam, 'kind': kind, 'same_as': same, 'rules': rules, 'note': note[:200]}))

# ---- types
F = 'crates/forge-tests/src/'
types = [
    ('Entry', 'fixtures.rs', 415, 'Forge hook entry of a settings file', 'hooks-session', 'test', [], 'user: bool, async_rewake: bool'),
    ('ANY_FILE', 'fixtures.rs', 122, 'role id of every file fixture', PD, 'test', [], ''),
    ('RULE', 'fixtures.rs', 173, 'rule id of the gg rules', PD, 'test', [F + 'gg.rs:174'], 'gg_project writes "t" and "no-todo" separately'),
    ('BY_HAND', 'fixtures.rs', 243, 'spec text: checks are not run by hand', 'notes-text-output', 'copy', [], 'product text restated for assertions'),
    ('STOPPED', 'fixtures.rs', 246, 'spec text: apply stopped', 'notes-text-output', 'copy', [], 'product text restated'),
    ('RERUN_YES', 'fixtures.rs', 248, 'spec text: re-run with --yes', 'notes-text-output', 'copy', [], 'product text restated'),
    ('TODO_RULE', 'fixtures.rs', 251, 'TODO rule fixture', PD, 'test', [], ''),
    ('TODO_MSG', 'fixtures.rs', 260, 'agent text of a TODO finding', PD, 'copy', [F + 'fixtures.rs:251'], 'repeats TODO_RULE\'s description by hand'),
    ('NOTE_RULE', 'fixtures.rs', 263, 'advice NOTE rule fixture', PD, 'test', [], ''),
    ('NOTE_MSG', 'fixtures.rs', 272, 'agent text of a NOTE finding', PD, 'copy', [F + 'fixtures.rs:263'], 'repeats NOTE_RULE\'s description'),
    ('SHIPIT_DENY', 'fixtures.rs', 275, 'guard fixture denying shipit', PD, 'test', [], ''),
    ('SHIPIT_REASON', 'fixtures.rs', 286, 'reason of the shipit guard', PD, 'copy', [F + 'fixtures.rs:275'], 'repeats SHIPIT_DENY\'s reason'),
    ('NO_MORE_HACKS', 'fixtures.rs', 289, 'no-increase grep rule fixture', PD, 'test', [], ''),
    ('READ_SECRETS', 'fixtures.rs', 299, 'permission fixture keeping secrets out', PD, 'test', [], ''),
    ('WEB_CHECK', 'fixtures.rs', 309, 'on-demand capability fixture', PD, 'test', [F + 'fixtures.rs:102'], ''),
    ('CLEAN_SHELL', 'gg.rs', 158, 'shell check passing without BROKEN lines', PD, 'test', [F + 'gg.rs:162'], ''),
    ('Request', 'http.rs', 25, 'request a loopback server got', TH, 'test', [], 'user_agent duplicates headers'),
    ('Reply', 'http.rs', 47, 'loopback server reply', TH, 'test', [], ''),
    ('HttpServer', 'http.rs', 69, 'loopback HTTP server', TH, 'test', [], ''),
    ('Lsp', 'lsp.rs', 14, 'LSP client of a Forge command', 'servers', 'test', [], 'pub notices is written, never read by any test'),
    ('Pin', 'npm.rs', 21, 'release pin of a bundled tool', 'tool-resolution-provision', 'copy', [F + 'uv.rs:31'], 'uv reads the same fields inline'),
    ('Pack', 'pack.rs', 22, 'pack tree builder', PD, 'test', [], ''),
    ('RUNNER', 'pack_test.rs', 27, 'variable making the packs binary run the cases', 'tests', 'test', [], 'harness-only variable'),
    ('CASE_KEYS', 'pack_test.rs', 30, 'test keys of an item holding cases', 'tests', 'copy', ['crates/forge-tools/src/audit.rs:74', 'crates/forge-packs/src/model/items.rs:1033'], 'lacks `fails`; catalogue tests are a list, not keyed'),
    ('RUN_FILE', 'pack_test.rs', 33, 'result file of a pack test run', 'tests', 'test', [], ''),
    ('KEEP_OLD', 'pack_test.rs', 36, 'age after which old pack test results go', 'tests', 'test', [F + 'paths.rs:172'], ''),
    ('BUILD_PROFILE', 'paths.rs', 59, 'cargo profile of the binary under test', TH, 'test', [F + 'bin/forge-t.rs:42'], 'pub but unused outside paths; forge-t writes the literal'),
    ('RUN_LOCK', 'paths.rs', 129, 'lock file of a run directory', TH, 'test', [F + 'pack_test.rs:139'], ''),
    ('TEST_PROJECT_DAYS', 'paths.rs', 172, 'age after which test projects go', TH, 'test', [F + 'pack_test.rs:36'], ''),
    ('PASSED_THROUGH', 'paths.rs', 234, 'variables passed through to Forge', TH, 'test', [], 'pub, used only in paths'),
    ('FINISH_SECS', 'process.rs', 15, 'wait for a process to end', TH, 'test', [], 'pub, used only in harness'),
    ('Signal', 'process.rs', 19, 'signal to send', TH, 'test', [], ''),
    ('Buffer', 'process.rs', 78, 'buffer a reader thread fills', TH, 'test', [], ''),
    ('Running', 'process.rs', 115, 'command running in the background', TH, 'test', [], ''),
    ('GIT_IDENTITY', 'project.rs', 17, 'fixed git identity and date', TH, 'test', [], ''),
    ('Project', 'project.rs', 40, 'one test\'s repository and sandbox', TH, 'test', [], 'private_cache: Cell<bool>'),
    ('Restore', 'project.rs', 384, 'git index restored on drop', TH, 'local', [], ''),
    ('RecordEntry', 'record.rs', 11, 'one [[table]] entry of a record', 'apply-writing', 'copy', ['crates/forge-apply/src/record.rs:406'], 'string map instead of the typed record'),
    ('Forge', 'run.rs', 24, 'command of a project', TH, 'test', [], 'named Forge, used for any program'),
    ('Run', 'run.rs', 187, 'what one run did', TH, 'test', [], ''),
    ('SHIPPED_CONFIG', 'selector.rs', 22, 'path of the shipped selector configuration', 'capabilities', 'test', [], 'reads a product crate file directly'),
    ('KEY_VARIABLE', 'selector.rs', 24, 'variable holding the dummy selector key', 'capabilities', 'test', [], ''),
    ('DUMMY_KEY', 'selector.rs', 26, 'dummy selector key', 'capabilities', 'test', [], 'pub, used only in selector'),
    ('CALL_PATH', 'selector.rs', 28, 'path selector calls are posted to', 'capabilities', 'test', [], ''),
    ('PROTOCOL', 'selector.rs', 30, 'selector protocol the harness speaks', 'capabilities', 'test', [], ''),
    ('Scripted', 'selector.rs', 53, 'one scripted selector value', 'capabilities', 'test', [], ''),
    ('Script', 'selector.rs', 61, 'what the loopback selector answers', 'capabilities', 'test', [], ''),
    ('Selector', 'selector.rs', 101, 'loopback capability selector', 'capabilities', 'test', [], ''),
    ('Decision', 'selector.rs', 261, 'decision line of the capability log', 'capabilities', 'copy', ['crates/forge-capabilities/src/log.rs:44'], 'selected: bool'),
    ('START_SECS', 'serve.rs', 17, 'start wait of a server', 'servers', 'test', [], 'also used as per-answer read timeout'),
    ('Served', 'serve.rs', 20, 'forge serve for one test', 'servers', 'test', [], ''),
    ('Session', 'session.rs', 25, 'one Claude Code session', 'hooks-session', 'test', [], 'user_level: bool'),
    ('ToolCall', 'session.rs', 37, 'one tool call', 'hooks-session', 'test', [], ''),
    ('Cycle', 'session.rs', 48, 'responses of a tool call carried through', 'hooks-session', 'test', [], ''),
    ('HookResponse', 'session.rs', 479, 'one hook process answer', 'hooks-session', 'test', [], ''),
    ('EXPECT_SECS', 'terminal.rs', 18, 'wait for a terminal text', TH, 'test', [], 'pub, used only in terminal'),
    ('Terminal', 'terminal.rs', 28, 'process under a pseudo-terminal', TH, 'test', [], ''),
    ('Key', 'terminal.rs', 231, 'key of the tour', TH, 'test', [], ''),
    ('Doc', 'yaml.rs', 7, 'content of a file a test writes', TH, 'test', [], 'named YAML but used for any pack file (templates too), dedented'),
]
for name, f, line, c, fam, kind, same, note in types:
    out.append(json.dumps({'type': name, 'file': F + f, 'line': line, 'concept': c, 'family': fam, 'kind': kind,
                           'same_as': same, 'note': note}))
open(INV + '/p1/h17.jsonl', 'w').write('\n'.join(out) + '\n')
print(len(out))
