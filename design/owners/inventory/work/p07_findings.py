import json
OUT = '/private/tmp/claude-503/s/086674814698/scratchpad/inv/p1/p07.findings.jsonl'
C = 'crates/forge-core/src/'
F = []
def f(code, family, concept, at, others, what, evidence, severity, input=''):
    F.append({'code': code, 'family': family, 'concept': concept, 'at': at, 'others': others, 'what': what,
              'evidence': evidence, 'severity': severity, 'input': input})

f('DUP', 'documents-config', 'text of a json value', C + 'keypath.rs:11',
  ['crates/forge-check/src/exec/keys.rs:166', 'crates/forge-apply/src/setup/edit.rs:135', 'crates/forge-tools/src/read/json.rs:26', 'crates/forge-check/src/exec/pattern.rs:24', 'crates/forge-tools/src/served.rs:189'],
  'Five other functions decide the text of a JSON value and give different answers. keys.rs setup_values turns the setup value into text with as_text, while the document value it is compared with (versions.rs version_at_least `want` against text(&m.value)) goes through keypath::text.',
  'keypath.rs: `Some(f) if n.is_f64() && f.fract() == 0.0 && f.abs() < 1e15 => format!("{f:.0}")`; keys.rs: `let as_text = |v: &Value| match v { Value::String(s) => s.clone(), other => other.to_string() };`; read/json.rs: `Value::Number(n) => Some(n.to_string()), ... _ => None`',
  'defect', 'value 1.0: keypath "1", keys.rs/edit.rs/read json "1.0"; null: keypath "", keys.rs "null", read json/pattern None')
f('DUP', 'documents-config', 'template filled by pairs', C + 'template.rs:83',
  ['crates/forge-app/src/servers.rs:435', 'crates/forge-app/src/audit.rs:299', 'crates/forge-app/src/environments.rs:340', 'crates/forge-app/src/pack/project.rs:57', 'crates/forge-app/src/pack/project.rs:165', 'crates/forge-check/src/exec/files/pair.rs:173', 'crates/forge-tools/src/config/mod.rs:354', 'crates/forge-apply/src/desired/commit.rs:45', 'crates/forge-apply/src/setup/propose.rs:118', 'crates/forge-apply/src/setup/propose.rs:186', 'crates/forge-apply/src/setup/propose.rs:212'],
  'template.rs says it is "the one reading and filling of every {name} a pack writes", filled in one pass. Eleven sites fill {name} with chained str::replace instead. A value gets read again for later placeholders, and {{...}} is not kept literal.',
  'audit.rs: `s.replace("{stem}", &stem).replace("{file}", &shown)`; pack/project.rs: `requirement.replace("{name}", &p.name).replace("{version}", &p.version)`',
  'drift', 'stem "a{file}" in audit.rs becomes "a<shown>"; template::fill would keep the value as written')
f('DUP', 'documents-config', 'placeholder names of a template', C + 'template.rs:45',
  ['crates/forge-packs/src/model/values.rs:240'],
  'forge-packs keeps its own placeholder scanner and uses it to validate templates at load. Unlike template::parts, it does not skip {{...}} Go-template spans, so load validation and rendering disagree.',
  'values.rs: `while let Some(start) = rest.find(\'{\') { let after = &rest[start + 1..]; match after.find([\'}\', \'{\', \' \', \'\\n\', \'\\t\']) {` (no `{{` case); template.rs: `if template[s..].starts_with("{{") { i = ...find("}}")...; continue; }`',
  'defect', '"{{name}}": values.rs placeholders gives ["name"]; template::placeholders gives []')
f('DUP', 'paths-files', 'whether a pattern has a wildcard', C + 'glob.rs:168',
  ['crates/forge-packs/src/model/environment.rs:77', 'crates/forge-tools/src/launch.rs:136'],
  'Two copies decide "is this a glob" without `{`. A brace pattern counts as a literal name there, while Glob::new treats it as alternatives.',
  'glob.rs: `pattern.contains([\'*\', \'?\', \'[\', \'{\'])`; environment.rs: `path.contains([\'*\', \'?\', \'[\'])`; launch.rs: `name.contains([\'*\', \'?\', \'[\'])`',
  'defect', 'launch.rs identities(["cfg/*.{yml,yaml}"]) treats it as one literal path, so the identity never changes when matching files change; environment.rs default_dir takes "{.venv,venv}" as a literal directory')
f('DUP', 'paths-files', 'lexical normal form of a path', C + 'relpath.rs:50',
  ['crates/forge-tools/src/served.rs:138'],
  'served.rs normal() re-implements lexical normalisation and pops on `..` even when there is nothing to pop, so a leading `..` is dropped instead of kept.',
  'served.rs: `std::path::Component::ParentDir => { out.pop(); }`; relpath.rs: `_ => out.push(c)` when no Normal component precedes',
  'defect', '"../a": served.rs normal gives "a", normalize_lexically gives "../a"')
f('DUP', 'paths-files', 'directory of a relative path', C + 'relpath.rs:69',
  ['crates/forge-check/src/catalogue.rs:67', 'crates/forge-model/src/files.rs:231', 'crates/forge-tools/src/config/mod.rs:45', 'crates/forge-apply/src/desired/tools.rs:109'],
  'Four more functions or inline expressions decide the directory of a repository path. None of them trims a trailing `/`.',
  'relpath.rs: `path.trim_end_matches(\'/\').rsplit_once(\'/\').map_or("", |(d, _)| d)`; catalogue.rs: `path.rsplit_once(\'/\').map_or("", |(d, _)| d)`; files.rs: `path.rfind(\'/\').map_or("", |i| &path[..i])`',
  'drift', '"a/b/": relpath "a", catalogue/files "a/b"')
f('DUP', 'paths-files', 'directories at and above a directory', C + 'relpath.rs:74',
  ['crates/forge-model/src/units.rs:242', 'crates/forge-check/src/exec/files/forbidden.rs:161'],
  'Two private ancestor walks beside relpath::ancestors, each with its own order and its own inclusion of self and the root.',
  'units.rs: `dir.match_indices(\'/\').map(|(i, _)| &dir[..i]).rev().chain(std::iter::once(""))`; forbidden.rs: `(1..parts.len()).map(|n| parts[..n].join("/")).collect()`',
  'drift', '')
f('DUP', 'tool-run', 'shell quoting of a word', C + 'shell.rs:4',
  ['crates/forge-app/src/servers.rs:441', 'crates/forge-app/src/exec.rs:93', 'crates/forge-app/src/activate.rs:171'],
  'Three shell quoting copies in forge-app. servers.rs shell_word has a different safe set; exec.rs and activate.rs always quote.',
  'shell.rs: `"@%+=:,./_-".contains(c)`; servers.rs: `matches!(c, \'-\' | \'_\' | \'.\' | \'/\' | \'=\' | \':\' | \',\' | \'+\' | \'@\')` (no %)',
  'drift', '"50%": shell::quote leaves it bare, servers.rs quotes it')
f('DUP', 'paths-files', 'whether a path is an executable file', C + 'fs.rs:58',
  ['crates/forge-app/src/exec.rs:123', 'crates/forge-guard/src/context.rs:30'],
  'Two verbatim copies of is_executable.',
  '`std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)`', 'drift')
f('DUP', 'tool-resolution-provision', 'executable named on PATH', C + 'world/env.rs:128',
  ['crates/forge-app/src/exec.rs:113'],
  'exec.rs on_path repeats the PATH walk plus its own is_executable copy, only to skip launcher directories, instead of an Env::find_executable that takes an exclusion.',
  'exec.rs: `.path_dirs().into_iter().filter(|d| !d.starts_with(&launchers)).map(|d| d.join(name)).find(|p| is_executable(p))`', 'drift')
f('DUP', 'paths-files', 'atomic write of a file', C + 'fs.rs:34',
  ['crates/forge-model/src/ports.rs:107', 'crates/forge-app/src/self_update.rs:86', 'crates/forge-core/src/world/http.rs:282', 'crates/forge-services/src/socket.rs:32', 'crates/forge-tools/src/provision/path.rs:45'],
  'Other sites write aside and rename by hand: MemoryFile::keep (which also swallows errors), the self-update binary replacement, download_verified (its own temp+persist), and two symbolic-link swaps.',
  'ports.rs: `let aside = dir.join(format!(".memory.{}", std::process::id())); ... if written.and_then(|()| std::fs::rename(&aside, &self.path)).is_err() { let _ = std::fs::remove_file(&aside); }`',
  'drift')
f('DUP', 'tool-resolution-provision', 'lock file of a release', C + 'release.rs:41',
  ['crates/forge-services/src/lock.rs:23', 'crates/forge-app/src/hook/store.rs:184'],
  'The lock file is opened (directory made, create, truncate(false), write) in three places.',
  'lock.rs: `File::options().create(true).truncate(false).write(true).open(path)`; store.rs: `OpenOptions::new().create(true).truncate(false).write(true).open(&path)`', 'drift')
f('DUP', 'report-status', 'debug log line appended', C + 'world/debug.rs:16',
  ['crates/forge-app/src/hook/runtime/effects.rs:30', 'crates/forge-capabilities/src/log.rs:91', 'crates/forge-services/src/server.rs:129'],
  'Four logs each open append files and write a line their own way. There is no owner for "append one line to a log".',
  'debug.rs: `std::fs::OpenOptions::new().create(true).append(true).open(path)`; server.rs: `std::fs::OpenOptions::new().create(true).append(true).open(path).ok()`', 'smell')
f('DUP', 'project-facts', 'order of two version texts', C + 'version.rs:160',
  ['crates/forge-core/src/version.rs:33', 'crates/forge-check/src/exec/keys/ops/versions.rs:43', 'crates/forge-check/src/exec/keys/ops/versions.rs:65'],
  'compare_dotted is a second ordering of version texts beside Version::coerce + Ord. version_at_least compares a coerced Version (printed back to text) with the raw `want`, so a `v`-prefixed want reads as 0.0.0. versions.rs full_version is a third reader.',
  'version.rs: `let digits: String = p.chars().take_while(char::is_ascii_digit).collect(); *slot = digits.parse().unwrap_or(0);`; versions.rs: `lowest(v).is_some_and(|lo| compare_dotted(&lo.to_string(), want).is_lt())`',
  'defect', 'want "v18" (version-at-least): parts("v18") = [0,0,0], so no value is ever below it and the rule never fails; compare_dotted("v1.2","1.0") is Less, coerce order is Greater')
f('DUP', 'project-facts', 'whether a version is in a range', C + 'version.rs:109',
  ['crates/forge-model/src/deps.rs:30', 'crates/forge-sdk/src/version.rs:35'],
  'Two DepVersion enums exist: forge-model (Unreadable) and forge-sdk (Unknown). Each re-decides satisfies() over VersionRange::contains.',
  'deps.rs: `DepVersion::Known(v) => range.contains(v, Prerelease::Included), DepVersion::Unreadable => true`; sdk: `DepVersion::Known(v) => range.contains(v, Prerelease::Included), DepVersion::Unknown => true`', 'drift')
f('DUP', 'project-facts', 'version coerced from a text', C + 'version.rs:33',
  ['crates/forge-sdk/src/version.rs:22', 'crates/forge-packs/src/load/support/versions.rs:15', 'crates/forge-check/src/exec/keys/ops/versions.rs:65'],
  'Three more readers turn loose version text into a semver: DepVersion::coerce (exact, then coerce), the packs tool-version reader (dotted check, then coerce), and full_version (regex, missing parts 9999).',
  'versions.rs: `let part = |i: usize| c.get(i).map_or("9999", |x| x.as_str());`', 'drift')
f('DUP', 'packs-loading-model', 'id of a text', C + 'ids.rs:131',
  ['crates/forge-packs/src/ids.rs:55', 'crates/forge-packs/src/ids.rs:62'],
  'forge-packs keeps a second identifier machinery: a verbatim is_segment and a name_type! macro (Arc<str>, parse, Display, AsRef, Borrow) with NameKind/NameError beside forge-core id_type!/IdKind/IdError.',
  'forge-packs ids.rs: `pub(crate) fn is_segment(s: &str) -> bool { ... b[0].is_ascii_lowercase() && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b\'-\') }`', 'drift')
f('DUP', 'tool-resolution-provision', 'sha256 checksum of a text', C + 'hash.rs:33',
  ['crates/forge-apply/src/record.rs:237'],
  'The record reader checks a sha256 with its own is_hash and keeps it as a String instead of Sha256Hex.',
  'record.rs: `s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b\'a\'..=b\'f\').contains(&b))`; hash.rs: `s.bytes().all(|b| b.is_ascii_hexdigit())` then lowercased',
  'drift', 'uppercase hex: Sha256Hex::parse accepts, record.rs is_hash refuses')
f('DUP', 'servers', 'path of a file uri', C + 'file_uri.rs:19',
  ['crates/forge-ecosystems/src/python/modules.rs:61'],
  'modules.rs re-implements percent-decoding of a file:// URL (direct_url.json) into a lossy String, although forge-ecosystems may use forge-core.',
  'modules.rs: `strip_prefix("file://").map(unescape)` ... `String::from_utf8_lossy(&out).into_owned()`',
  'drift', '"file:///x%FF": path_of gives byte 0xFF, unescape gives U+FFFD')
f('DUP', 'notes-text-output', 'reason a failed process gives', C + 'failure.rs:11',
  ['crates/forge-check/src/exec/action/check.rs:15'],
  'Two summaries of what a process printed: failure::reason keeps the last 5 non-empty lines, while excerpt keeps the first N. Each spells its own empty text.',
  'failure.rs: `return "it printed nothing".to_owned();`; check.rs: `if kept.is_empty() { "(it printed nothing)".to_owned() }`', 'smell')
f('DUP', 'git-change-turn', 'paths of nul-separated output', C + 'world/git.rs:158',
  ['crates/forge-app/src/hook/snapshot.rs:60', 'crates/forge-app/src/hook/snapshot.rs:238', 'crates/forge-check/src/base_tree.rs:195', 'crates/forge-check/src/exec/files.rs:169'],
  'NUL-separated git output is split in four other places.', 'snapshot.rs: `out.stdout.split(|b| *b == 0).map(|s| String::from_utf8_lossy(s).into_owned())`', 'drift')
f('DOC', 'git-change-turn', 'paths of nul-separated output', C + 'world/git.rs:4',
  ['crates/forge-app/src/hook/snapshot.rs:60', 'crates/forge-check/src/base_tree.rs:195', 'crates/forge-check/src/exec/files.rs:169'],
  'The module doc claims a single parser that the code does not have.', '`NUL-separated output is parsed here, nowhere else.`', 'smell')
f('DUP', 'git-change-turn', 'git invocation with forge flags', C + 'world/git.rs:97',
  ['crates/forge-app/src/hook/snapshot.rs:186'],
  'The snapshot builds its git invocations through Proc and repeats the Git port\'s fixed flags and variables.',
  'snapshot.rs: `.args(["-c", "core.quotePath=false", "-c", "maintenance.auto=false"]) ... .env("GIT_OPTIONAL_LOCKS", "0")`', 'drift')
f('DUP', 'git-change-turn', 'changed paths of the working tree', C + 'world/git.rs:210',
  ['crates/forge-app/src/hook/snapshot.rs:49'],
  'The snapshot runs its own `git status --porcelain=v2 -z` with --ignore-submodules=all. GitRepo::status_paths uses porcelain v1 without that flag.',
  'snapshot.rs: `"status", "--porcelain=v2", "-z", "--branch", "--no-renames", "--untracked-files=all", "--ignore-submodules=all"`', 'drift',
  'a modified submodule appears in status_paths but not in the snapshot status')
f('DUP', 'git-change-turn', 'head commit', C + 'world/git.rs:226',
  ['crates/forge-app/src/pack/judge.rs:166'],
  'judge.rs runs `rev-parse HEAD` itself instead of GitRepo::head.', 'judge.rs: `let head = git.run(&["rev-parse", "HEAD"]).map_err(|e| e.to_string())?;`', 'smell')
f('DUP', 'state-cache', 'whether a path is inside forge roots', C + 'world/home.rs:157',
  ['crates/forge-app/src/hook/runtime/mod.rs:404', 'crates/forge-app/src/hook/runtime/mod.rs:61'],
  'outside_area decides lexical-or-physical containment again. Its canonical_parent resolves only the direct parent, whereas home.rs physically resolves the deepest existing ancestor.',
  'mod.rs: `(Some(dir), Some(name)) => dir.canonicalize().map_or_else(|_| path.to_path_buf(), |d| d.join(name))`', 'drift',
  'a not-yet-existing file two levels under a symlinked temp dir: canonical_parent fails and returns the path unresolved')
f('DUP', 'tool-resolution-provision', 'platform of this machine', C + 'platform.rs:45',
  ['crates/forge-app/src/environments.rs:335', 'crates/forge-core/src/world/git.rs:70', 'crates/forge-app/src/pipeline.rs:108'],
  'The OS is decided by cfg!(target_os) in two other places. pipeline.rs maps an unsupported platform to Linux by a catch-all (DR5).',
  'environments.rs: `let config = if cfg!(target_os = "macos") {`; pipeline.rs: `Some(PlatformOs::Darwin) => Os::Macos, _ => Os::Linux,`', 'drift')
f('DUP', 'tool-resolution-provision', 'text of a platform', C + 'platform.rs:93',
  ['crates/forge-tools/src/provision.rs:45'],
  'The "<os>-<arch>" join is spelled in Display and again in platform_keys, each with its own musl suffix.',
  'provision.rs: `let base = format!("{}-{}", platform.os_name(), platform.arch_name());`', 'smell')
f('DUP', 'cli-composition', 'program name of forge', C + 'world/http.rs:215',
  [C + 'lib.rs:35', C + 'lib.rs:38'],
  'The user agent re-spells PROGRAM and FORGE_VERSION.', '`.user_agent(concat!("claude-forge/", env!("CARGO_PKG_VERSION")))`', 'drift')
f('DUP', 'tool-run', 'start of the group watcher', C + 'world/proc.rs:588',
  ['crates/forge-cli/src/cli.rs:70'],
  'forge-core hard-codes the hidden subcommand name that forge-cli declares as clap Command::Reap. Nothing ties the two together.', '`cmd.arg("reap")`', 'drift')
f('DUP', 'tool-run', 'command of an invocation', C + 'world/proc.rs:267',
  [C + 'world/proc.rs:583'],
  'Watcher::start builds a second Command by hand (env_clear, envs, process_group) bypassing Proc::command.', '`let mut cmd = Command::new(&self.program); cmd.arg("reap").env_clear().envs(self.env.vars())`', 'smell')
f('DUP', 'tool-resolution-provision', 'sha256 checksum of a file', C + 'hash.rs:51',
  [C + 'world/http.rs:283', C + 'world/http.rs:299'],
  'Streamed sha256 with a 64 KiB buffer and an Interrupted retry is written twice: Sha256Hex::of_file, and download_verified with copy_limited.', 'hash.rs: `let mut buf = vec![0u8; 64 * 1024];`; http.rs: `let mut buf = vec![0u8; 64 * 1024];`', 'smell')
f('DUP', 'documents-config', 'json number of a whole float', C + 'yaml.rs:360',
  [C + 'keypath.rs:16', C + 'toml_doc.rs:50'],
  'How a whole float becomes JSON is decided three ways. YAML turns 1.0 into the integer 1 (up to 2^53); TOML and JSONC keep the float 1.0; keypath::text prints whole floats bare only below 1e15. Values compared with Value equality differ by source format.',
  'yaml.rs: `if f.fract() == 0.0 && f.abs() <= SAFE { return Value::Number((f as i64).into()); }`; toml_doc.rs: `toml::Value::Float(f) => serde_json::Number::from_f64(f)...`',
  'drift', 'YAML `x: 1.0` gives 1, TOML `x = 1.0` gives 1.0; 1e15 prints "1000000000000000" from YAML but "1000000000000000.0" from keypath::text')
f('DUP', 'apply-writing', 'toml table at a dotted path', C + 'toml_doc.rs:8',
  ['crates/forge-ecosystems/src/python/mod.rs:209', 'crates/forge-tools/src/config/dialect.rs:690'],
  'TOML tables are walked or created by hand elsewhere. The comment in toml_doc says it is "the one walk".',
  'ecosystems: `.entry("project").or_insert_with(|| toml_edit::Item::Table(toml_edit::Table::new()))` (not implicit)', 'drift')
f('DUP', 'documents-config', 'json value of a toml text', C + 'toml_doc.rs:39',
  ['crates/forge-app/src/self_update.rs:30'],
  'self_update parses the install marker with toml::from_str directly and drops the error.', '`let value: toml::Value = toml::from_str(&text).ok()?;`', 'smell')
f('DUP', 'state-cache', 'repository id of a physical path', C + 'world/home.rs:33',
  ['crates/forge-services/src/socket.rs:26'],
  'The short sha256 of a path (8 bytes, hex) is computed in two places.',
  'socket.rs: `let digest = Sha256::digest(path.as_os_str().as_encoded_bytes()); tmpdir.join(format!("forge-{}.sock", hex(&digest[..8])))`', 'smell')

f('INV8', 'test', 'test: declared error lines win', C + 'failure.rs:30', ['crates/forge-core/tests/core.rs:1'],
  'There is a #[cfg(test)] unit-test module in library crate forge-core, plus an integration test file of the library. INV8 says behaviour is tested only through the binary.',
  '`#[cfg(test)] mod tests { use super::reason; #[test] fn declared_lines_win_wherever_they_are() {`', 'smell')
f('DEAD', 'cli-composition', 'environment snapshot of values', C + 'world/env.rs:81', [],
  'Env::from_vars has no caller in product or tests, so World::new no longer needs to be pub.', '`pub fn from_vars(vars: impl IntoIterator<Item = (OsString, OsString)>, cwd: Option<PathBuf>) -> Env {`', 'smell')
f('DEAD', 'state-cache', 'cache root', C + 'world/home.rs:147', [],
  'Home::cache_root has no product caller.', '`pub fn cache_root(&self) -> &Path {`', 'smell')
f('DEAD', 'documents-config', 'value of an ini key', C + 'ini.rs:91', ['crates/forge-core/tests/core.rs:449'],
  'Ini::get is called only by forge-core\'s own tests.', '`pub fn get(&self, section: &str, key: &str) -> Option<String> {`', 'smell')
f('ERR', 'cli-composition', 'forced choice of a variable', C + 'world/env.rs:242',
  ['crates/forge-app/src/hook/mod.rs:61', 'crates/forge-app/src/hook/mod.rs:62', 'crates/forge-app/src/hook/mod.rs:95'],
  'EnvError (name, value, expected) is built but every caller drops it with unwrap_or or `if let Ok`. An invalid FORGE_ASK_REVIEW/FORGE_EDIT_TYPECHECK is ignored without a note, and the error type is never rendered.',
  'hook/mod.rs: `ask_review: env.ask_review().unwrap_or(Forced::Auto),`', 'smell', 'FORGE_ASK_REVIEW=alwyas runs as Auto silently')
f('DOC', 'hooks-session', 'snapshot budget of the environment', C + 'world/env.rs:266', ['spec/09-session.md:237'],
  'u64::from_str accepts a leading `+`. Spec 09.53 takes the variable only when it is decimal digits alone and ignores any other value.',
  '`v.parse::<u64>().map(|s| Some(Duration::from_secs(s)))`', 'defect', 'FORGE_SNAPSHOT_TIMEOUT=+5: budget 5 s; spec says ignored, budget stays 3 s')
f('KNOB', 'hooks-session', 'snapshot budget of the environment', C + 'world/env.rs:262', ['crates/forge-tests/tests/forge/s09_session/pre_tool.rs:206'],
  'FORGE_SNAPSHOT_TIMEOUT is spec\'d (09.53), but only the behaviour suite sets it, to force the skip path. It is a test knob in product.', '`self.get("FORGE_SNAPSHOT_TIMEOUT")`', 'smell')
f('ERR', 'tool-resolution-provision', 'proxy of the http client', C + 'world/http.rs:186', [],
  'An HTTPS_PROXY/ALL_PROXY that ureq cannot parse is dropped silently. Downloads then go direct, with no note.',
  '`let p = ureq::Proxy::new(self.proxy.as_deref()?).ok()?; ... b.build().ok()`', 'defect', 'HTTPS_PROXY="proxy.corp:3128 " (unparsable): downloads bypass the proxy without a note')
f('ERR', 'tool-resolution-provision', 'body reader of a download', C + 'world/http.rs:228', [C + 'world/http.rs:248'],
  'Timeouts are mapped to HttpError::TimedOut only in post_json. A GET or download timeout goes through From<ureq::Error> and becomes Network("..."), so TimedOut is never produced for downloads.',
  'post_json: `ureq::Error::Timeout(_) => HttpError::TimedOut,`; From: `other => HttpError::Network(other.to_string())`', 'defect', 'a release download past DOWNLOAD_TIMEOUT reports "network error: ..." instead of "timed out"')
f('ERR', 'git-change-turn', 'file content at a revision', C + 'world/git.rs:240',
  [C + 'world/git.rs:115', C + 'world/git.rs:216', C + 'world/git.rs:288', C + 'world/git.rs:264'],
  'Every git failure is turned into an answer: toplevel reports NotARepository, rev_parse and show return None (absent), on_branch false, show_many a size of 0. A corrupt object or a permission error reads as "the file is absent at base".',
  'show: `Err(GitError::Failed { .. }) => Ok(None),`; toplevel: `Err(GitError::Failed { .. }) => Err(GitError::NotARepository(dir.to_path_buf())),`', 'smell')
f('ERR', 'paths-files', 'whether a path matches a glob', C + 'glob.rs:135', [C + 'keypath.rs:205', C + 'glob.rs:80'],
  'Regex engine errors (backtrack limit) count as no match, both in Glob::is_match and in a key path regex step. A poisoned glob cache is skipped silently.',
  'glob.rs: `g.is_match(rest).unwrap_or(false)`; keypath.rs: `let c = re.captures(k).ok()??;`', 'smell')
f('ERR', 'apply-writing', 'value at a key path of a json document', C + 'json_edit.rs:93', [C + 'json_edit.rs:104', C + 'json_edit.rs:295', C + 'json_edit.rs:56'],
  'JsonDoc read helpers turn a parse failure into None or false, and value_text falls back to compact JSON when serialisation fails.', '`let tree = self.tree().ok()?;`', 'smell')
f('DR16', 'other', 'pub items used only inside forge-core', C + 'yaml.rs:295',
  [C + 'world/proc.rs:502', C + 'world/mod.rs:46', C + 'archive.rs:55', C + 'world/env.rs:128', C + 'world/env.rs:179', C + 'world/env.rs:184', C + 'world/env.rs:194', C + 'world/env.rs:274', C + 'world/env.rs:279', C + 'world/git.rs:174', C + 'world/git.rs:216', C + 'world/home.rs:111', C + 'world/home.rs:239', C + 'world/home.rs:284', C + 'world/home.rs:299', C + 'world/http.rs:275', C + 'world/proc.rs:261'],
  'These functions are pub but have no caller outside forge-core (unreachable_pub, VIS).', '`pub fn resolve_plain(s: &str) -> Value {`; `pub fn kill_group(pid: u32) {`', 'smell')
f('NAME', 'tool-resolution-provision', 'exact release version of a text', C + 'ids.rs:331', [],
  'ReleaseVersion derives PartialOrd/Ord over Arc<(Box<str>, Version)>, so it orders by text before version, although the doc says it is "compared as a version". No caller sorts it today, which is why this is drift.',
  '`#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)] ... pub struct ReleaseVersion(Arc<(Box<str>, Version)>);`', 'drift', 'ReleaseVersion("1.10.0") < ReleaseVersion("1.9.0") is true')
f('DOC', 'packs-loading-model', 'message of an id problem', C + 'ids.rs:75', [C + 'ids.rs:326'],
  'The Component message names `.` as allowed, but SessionId is checked with allow_dot = false.', '`IdProblem::Component => "it must be 1 to 128 characters of [A-Za-z0-9._+-] starting with a letter or digit"`', 'smell', 'SessionId "a.b" is refused with a message saying "." is allowed')
f('DR3', 'documents-config', 'key path segment of a text', C + 'keypath.rs:143', [],
  'A regex segment cannot carry a filter: the guard rejects the `[k=v]` split when the body ends with `/`, so `/re/[k=v]` becomes a literal name. The module doc allows an optional filter on every segment kind.',
  '`Some((b, f)) if !b.ends_with(\'/\') || b.len() == 1 => {`', 'defect', 'key path "/^tool\\./[name=x]" matches only a key literally named "/^tool\\./[name=x]"')
f('DOC', 'documents-config', 'blanks and comments skipped', C + 'jsonc.rs:172', [],
  'An unterminated block comment at the end is accepted, and a byte-order mark is skipped between any two tokens, not only at the start.',
  '`None => self.i = self.b.len(),`; `} else if self.rest().starts_with(b"\\xEF\\xBB\\xBF") {` inside the skip loop', 'defect', '"{} /* x" parses as {} instead of an error')
f('INV7', 'hooks-session', 'claude config directory', C + 'world/env.rs:169',
  [C + 'world/env.rs:134', C + 'world/env.rs:140', C + 'world/env.rs:145', C + 'world/env.rs:160', C + 'world/env.rs:175', 'crates/forge-app/src/project.rs:63'],
  'forge-core knows Claude Code\'s variables (CLAUDECODE, CLAUDE_CODE_ENTRYPOINT, CLAUDE_CODE_TMPDIR, CLAUDE_PROJECT_DIR, CLAUDE_ENV_FILE, CLAUDE_CONFIG_DIR) and the ~/.claude layout. INV7 confines Claude Code knowledge to forge-app\'s host module; INV3 puts environment reads in forge-core. The architecture leaves this tension unresolved.',
  '`self.absolute_path("CLAUDE_CONFIG_DIR").or_else(|| self.home_dir().map(|h| h.join(".claude")))`', 'smell')
f('DOC', 'notes-text-output', 'agent text of a finding', C + 'output.rs:130', [],
  'ARCHITECTURE puts Output rendering at the edge (forge-app, forge-cli), but forge-core renders agent_text, person_text and the JSON form of findings.',
  'ARCHITECTURE: "rendered at the edge: hook JSON, the report, the terminal. | forge-app, forge-cli"; output.rs: `pub fn agent_text(&self) -> String {`', 'smell')
f('SIZE', 'tool-run', 'output of a finished run', C + 'world/proc.rs:317', [],
  'Proc::run is 76 code lines: spawn, stdin feeder thread, two captures, deadline wait, stream drain and debug log in one function.', '`pub fn run(&self, inv: &Invocation) -> Result<ProcOutput, ProcError> {`', 'smell')
f('LIT', 'tool-run', 'start of a child', C + 'world/proc.rs:307', [C + 'world/proc.rs:520', C + 'world/proc.rs:530', C + 'world/git.rs:305', C + 'world/git.rs:70', C + 'ids.rs:125', C + 'hash.rs:54'],
  'Bare numbers and texts in logic: the ETXTBSY retry count and backoff, the wait backoff, the default-branch names, the macOS git shim path, the 128-byte component limit and buffer sizes.',
  '`Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 20 => { tries += 1; thread::sleep(Duration::from_millis(10 * tries)); }`', 'smell')
f('NAME', 'tool-run', 'guard of the signals for a run', C + 'world/interrupt.rs:57', [C + 'world/interrupt.rs:1', C + 'world/interrupt.rs:23'],
  'The module doc says a check run holds a Guard, but the type doc and Flags call it a commit run.', '`/// A commit run\'s guard: while it lives a signal interrupts the run instead of ending the process.`', 'smell')
f('DOC', 'servers', 'temporary directory', C + 'world/env.rs:148', ['crates/forge-app/src/pack/test.rs:56'],
  'The doc limits tmpdir to too-long socket paths, but pack test uses it as its scratch root.', '`/// \\`TMPDIR\\` when absolute, else \\`/tmp\\`: where a socket path too long for its own directory goes.`', 'smell')
f('DR4', 'apply-writing', 'json object document of a text', C + 'json_edit.rs:73', [C + 'world/home.rs:239', C + 'world/env.rs:159'],
  'Option is used for meaning: None is an absent file (JsonDoc::parse), the user level (level_state_dir), or the working directory (claude_project_dir).', '`pub fn parse(text: Option<&str>) -> Result<JsonDoc, JsonEditError> {`', 'smell')
f('DR1', 'tool-resolution-provision', 'release mirror base url', C + 'world/http.rs:125', [],
  'A serde wire type for <config>/downloads.yaml lives in forge-core and is read there. Other configuration files are parsed at the forge-packs edge.', '`#[derive(Deserialize)] #[serde(deny_unknown_fields)] struct DownloadsFile { mirror: String }`', 'smell')

with open(OUT, 'w') as out:
    for x in F:
        out.write(json.dumps(x) + '\n')
print(len(F))
