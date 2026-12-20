import json
T = "crates/forge-tools/src/"
OUT = "/private/tmp/claude-503/s/086674814698/scratchpad/inv/p1/p16.findings.jsonl"
F = []
def f(code, family, concept, at, others, what, evidence, severity, input=""):
    F.append(dict(code=code, family=family, concept=concept, at=at, others=others, what=what, evidence=evidence, severity=severity, input=input))

# ---------------- defects ----------------
f("DOC", "tool-run", "reader placeholders of an operation run", T+"ops.rs:341",
  ["crates/forge-packs/src/load/support/versions.rs:114", "crates/forge-check/src/exec/action/tool.rs:34", T+"sdk.rs:83", "packs/terraform/tools/trivy.yaml:19"],
  "`{cache}` is a reader placeholder the loader accepts (READER_NAMES) and OpInputs documents, but no run fills it (forge-check sets scratch/dir/report/state_dir, the SDK port scratch/report); fill() leaves an unknown placeholder as written, so the tool gets the literal word.",
  "_ => inputs.reader.get(n).cloned(),   // READER_NAMES: &[\"scratch\", \"cache\", \"dir\"]   // trivy: --cache-dir, '{cache}'",
  "defect", "terraform/misconfig on a changed .tf: trivy runs `--cache-dir {cache}` from the unit's directory and makes a directory literally named `{cache}` there")
f("DUP", "tool-resolution-provision", "note kind of a provision error", "crates/forge-app/src/apply/mod.rs:228",
  [T+"provision.rs:247", T+"provision.rs:261"],
  "forge apply prints every ensure_all failure as a `machine` note; the kind 06.93 assigns (ProvisionError::note_kind) is decided in forge-tools and ignored; ProvisionError::note, which uses it, has no caller.",
  "ctx.out.note(&Note::new(NoteKind::Machine, format!(\"{tool}: {e}\")));  vs  ProvisionError::Checksum { .. } ... => NoteKind::Config",
  "defect", "a pinned release whose download does not match its sha256 during `forge apply`: note kind `machine` instead of `config`; NoInstaller/Cache: `machine` instead of `forge-failure`")
f("DUP", "tool-run", "why a process failed", T+"provision.rs:563",
  ["crates/forge-core/src/failure.rs:11", T+"provided.rs:70", T+"audit.rs:65"],
  "Three places pick a failure line by position (installer: last stderr line; provider: last line of both; audit: first 3 lines) while forge_core::failure::reason owns the reason (declared error lines, else the last 5 lines) and says 'never one line picked by position'.",
  "let why = stderr.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or(\"no error message\");",
  "defect", "an installer that prints `error: no matching distribution` then `hint: use --pre` gives `uv could not install … (hint: use --pre)`, the error line lost")
f("DUP", "sdk", "reading of an operation run for a reader", T+"sdk.rs:73",
  ["crates/forge-check/src/exec/action/tool.rs:21", "crates/forge-check/src/exec/action/once.rs:36", "crates/forge-check/src/exec/action/once.rs:92"],
  "The SDK port re-implements the rule run's reader setup (scratch/report placeholders, writes, copies, report read, ReadContext, keep and bound filters). They differ: SDK gives no `{dir}`, no `{report}` for an Output reader, ReadContext.file None for `each: file`, ignores `each`.",
  "let mut placeholders = BTreeMap::from([(\"scratch\".to_owned(), work.display().to_string())]);  vs  forge-check: scratch, dir, report",
  "defect", "pack code calling a tool operation whose template or `fails` text names `{dir}`: the SDK passes the literal `{dir}`; a rule run passes the unit directory")
f("DUP", "sdk", "files a reader writes for a run", T+"sdk.rs:169",
  ["crates/forge-check/src/exec/action/tool.rs:223"],
  "Copy of forge-check write_files; `writes.from: blocks` is refused here and written there.",
  "WrittenFrom::Blocks { .. } => return Ok(Some(format!(\"{}'s reader writes kept blocks …\")))",
  "drift")
f("DUP", "sdk", "data entry `<data>.<key>`", T+"sdk.rs:199",
  ["crates/forge-check/src/exec/action.rs:204", "crates/forge-check/src/exec/action.rs:210", T+"sdk.rs:206"],
  "data_entry and kept_codes are copies of forge-check data_entry/data_list (same split and list filter), over a different data source.",
  "let (name, key) = entry.split_once('.').unwrap_or((entry, \"\"));",
  "drift")
f("DUP", "tool-run", "location form of a diagnostic line", T+"read/diagnostics.rs:16",
  ["crates/forge-check/src/exec/shell.rs:110"],
  "Two regexes for `path:line[:column] message`. diagnostics requires a dotted path without spaces; shell.rs accepts any path without ':'.",
  "(?P<path>[^\\s:]+\\.[^\\s:]+):(?P<line>[0-9]+)…  vs  (?P<path>[^:\\s][^:]*?):(?P<line>[0-9]+)…",
  "defect", "a tool printing `Makefile:12: missing separator` or `my file.py:3: E1`: a shell rule finds it, a plain-diagnostics read of the same output does not")
f("DUP", "paths-files", "repository path of a path a tool printed", T+"read/mod.rs:240",
  ["crates/forge-check/src/exec/action.rs:179", "crates/forge-check/src/exec/mod.rs:188"],
  "ReadContext strips the root, its canonical form, the copies and scratch, and every './'; forge-check action::repo_path strips only exec.root/exec.repo as given.",
  "let canonical = std::fs::canonicalize(p)…  vs  for root in [exec.root, exec.repo] { if let Ok(rel) = p.strip_prefix(root) …",
  "defect", "repository at /tmp/r (macOS /private/tmp/r): a tool printing /private/tmp/r/a.py gives `a.py` through a reader, an absolute path through forge-check action::repo_path")
f("DUP", "servers", "diagnostic of an LSP diagnostic", T+"served.rs:186",
  ["crates/forge-ecosystems/src/lsp.rs:316", T+"served.rs:272"],
  "The served output reads LSP diagnostics (position, code, message, severity) inline; forge-ecosystems lsp::diagnostic reads the same JSON differently.",
  "d[\"message\"].as_str()….lines().next()  vs  .split('\\n').collect::<Vec<_>>().join(\" \")",
  "defect", "a diagnostic with message \"Type X\\nis not assignable\": the served run shows `Type X`, the type service `Type X is not assignable`")
f("DUP", "units-placement", "unit holding a repository path", T+"launch.rs:172",
  ["crates/forge-model/src/units.rs:119", "crates/forge-check/src/exec/mod.rs:292", "crates/forge-app/src/hook/cache.rs:47"],
  "Deepest unit holding a path decided in three crates; they disagree on a path equal to a unit directory.",
  "rel == d.as_str() || rel.starts_with(&format!(\"{d}/\"))  vs  path.strip_prefix(u.dir.as_str()).is_some_and(|r| r.starts_with('/'))",
  "drift", "path `packages/a` (a unit's own directory): Launches::unit_of and SharedRun::owner give `packages/a`, Units::of_path gives the root")
f("DUP", "state-cache", "identity of a file", T+"launch.rs:126",
  [T+"versions.rs:26", "crates/forge-app/src/environments.rs:299"],
  "Three file identities: launch uses mtime with nanoseconds; Identity::of and the environment ask inputs use whole seconds.",
  "format!(\"{}:{}:{}.{}\", p.display(), m.size(), m.mtime(), m.mtime_nsec())  vs  link.mtime() … real.mtime()",
  "drift", "an executable replaced by one of the same size within the same second: the version cache keeps the old version; a launch sees the change")

# ---------------- drift / smell DUPs ----------------
f("DUP", "paths-files", "path with . and .. resolved", T+"served.rs:138",
  ["crates/forge-core/src/relpath.rs:50", "crates/forge-core/src/relpath.rs:7"],
  "served::normal is a copy of relpath::normalize_lexically, and `in_repo` (normal + strip_prefix) of relpath::relative_to (which also normalises the root).",
  "std::path::Component::ParentDir => { out.pop(); }",
  "drift", "relative `../x`: normal gives `x`, normalize_lexically keeps `../x`")
f("DUP", "paths-files", "whether a path is under a folder", T+"served.rs:153",
  ["crates/forge-check/src/run/steps.rs:153", "crates/forge-app/src/hook/cache.rs:50", "crates/forge-model/src/roles/parts.rs:109", "crates/forge-apply/src/setup/propose.rs:324", T+"launch.rs:175"],
  "The same `d.is_empty() || p.starts_with(d/)` predicate is written in six places with no owner in forge-core relpath.",
  "folders.iter().any(|d| d.is_empty() || file.starts_with(&format!(\"{d}/\")))",
  "smell")
f("DUP", "paths-files", "repository path of a name under a directory", T+"config/mod.rs:37",
  ["crates/forge-core/src/relpath.rs:84", "crates/forge-core/src/relpath.rs:69", "crates/forge-core/src/relpath.rs:74", T+"config/mod.rs:45"],
  "config::join/parent and location()'s upward loop re-implement relpath::join, dir_of and ancestors.",
  "(false, false) => format!(\"{dir}/{name}\"),",
  "drift", "a location file `./ruff.toml` under `pkg`: config::join gives `pkg/./ruff.toml`, relpath::join `pkg/ruff.toml`")
f("DUP", "documents-config", "path of Forge's layer of a tool", T+"config/mod.rs:160",
  [T+"config/mod.rs:136", T+"config/mod.rs:459", "crates/forge-apply/src/desired/tools.rs:157"],
  "`.forge/tools/<file>` is spelled four times (own_layer via join, forge_layer, include_edits and forge-apply via format!).",
  "let layer = format!(\"{FORGE_LAYERS}/{}\", inc.file);",
  "drift")
f("DUP", "tool-run", "codes a run keeps", T+"ops.rs:230",
  ["crates/forge-check/src/exec/mod.rs:301", T+"sdk.rs:148"],
  "ops::Codes {Every, Only} with keeps() is the same type as forge-check exec::Codes; the `keep` data filter is a third inline copy.",
  "Codes::Only(codes) => code.is_some_and(|c| codes.iter().any(|k| k == c)),  vs  Codes::Only(codes) => code.is_some_and(|c| codes.contains(c)),",
  "drift")
f("DUP", "sdk", "SDK value of a core note or severity", T+"sdk.rs:219",
  ["crates/forge-sdk/src/action.rs:502", T+"sdk.rs:156", "crates/forge-check/src/exec/action/code.rs:170"],
  "Core→SDK maps are hand-written in forge-tools and forge-check while the SDK→core maps are From impls in forge-sdk.",
  "Severity::Error => sdk::Severity::Error,  (also forge-check code.rs:171)",
  "smell")
f("DUP", "documents-config", "text of a JSON scalar", T+"read/json.rs:26",
  ["crates/forge-core/src/keypath.rs:11"],
  "read::json::text and keypath::text answer the same question differently.",
  "Value::Number(n) => Some(n.to_string()),  vs  f.fract() == 0.0 … format!(\"{f:.0}\")",
  "drift", "a JSON report field `1.0`: reader field `1.0`, keypath text `1`; null: None vs empty")
f("DUP", "documents-config", "segments of a JSON pointer", T+"config/mod.rs:306",
  ["crates/forge-packs/src/model/support.rs:544", "crates/forge-apply/src/setup/edit.rs:38", T+"config/mod.rs:353", "crates/forge-packs/src/issues.rs:173"],
  "JSON pointer unescape is written three times and escape twice, with no owner in forge-core.",
  "pointer.split('/').skip(1).map(|p| p.replace(\"~1\", \"/\").replace(\"~0\", \"~\"))",
  "smell")
f("DUP", "tool-run", "words of a template value word", T+"launch.rs:114",
  [T+"ops.rs:319", "crates/forge-packs/src/load/support/versions.rs:190", T+"resolve.rs:551"],
  "launch::flagged copies ops::value_words (only the `{name:flag}` form); the 'environment.' namespace is built in resolve and tested in three places.",
  "if !name.starts_with(\"environment.\") && !spec.provided.contains_key(name) { return None; }",
  "drift")
f("DUP", "tool-run", "launcher script running an argv", T+"provision.rs:591",
  ["crates/forge-check/src/exec/shell.rs:243", "crates/forge-app/src/exec.rs:92"],
  "Three writers of a `#!/bin/sh exec … \"$@\"` launcher (quoting via shell::quote, shell::join, a local quoted()), with 0o755 set three ways.",
  "let script = format!(\"#!/bin/sh\\nexec {} \\\"$@\\\"\\n\", line.join(\" \"));",
  "drift")
f("DUP", "tool-run", "first executable named on the search path", T+"runner.rs:36",
  ["crates/forge-core/src/world/env.rs:128", "crates/forge-app/src/exec.rs:112"],
  "SearchPath::find, Env::find_executable and forge-app on_path (with its own is_executable copy) answer the same question.",
  "if name.contains('/') { return None; }  vs  self.path_dirs().into_iter().map(|d| d.join(name)).find(|p| is_executable(p))",
  "drift", "name `bin/tool`: SearchPath gives None, Env::find_executable joins it under each PATH dir")
f("DUP", "tool-run", "text of a file with neutralised texts", T+"ops.rs:153",
  ["crates/forge-core/src/fs.rs:64"],
  "Copies::text replaces on the UTF-8 text (None otherwise); the command line's copies use copy_replacing on bytes.",
  "let text = std::fs::read_to_string(file).ok()?;",
  "drift", "a non-UTF-8 file among a run's files: copied with replacements for the command line, left out of the server's overlay")
f("DUP", "packs-loading-model", "tool by id", T+"spec.rs:19",
  ["crates/forge-packs/src/catalog.rs:26", "crates/forge-packs/src/catalog.rs:84"],
  "ToolSpecs is a second by-id index of the Catalog's tools, each Tool cloned into an Arc; Catalog::tool/tools answer the same.",
  "ToolSpecs { by_id: tools.into_iter().map(|t| (t.id.clone(), Arc::new(t.clone()))).collect() }",
  "smell")
f("DUP", "tool-run", "text of a refusal", "crates/forge-app/src/report/sources/tools.rs:74",
  [T+"ops.rs:98", T+"resolve.rs:207", "crates/forge-app/src/report/sources/tools.rs:90", T+"resolve.rs:686"],
  "forge-app re-renders Refusal::Cannot and Unavailable::NotCovered texts itself, and version_lines re-words VersionUnreadable, instead of the one Display.",
  "let need = need.map(|n| format!(\" (it needs {tool} {n} or later)\")).unwrap_or_default();",
  "drift")
f("DUP", "report-status", "audit status shown", "crates/forge-app/src/report/sources/rules.rs:197",
  [T+"audit.rs:40"],
  "AuditStatus::line has no caller; the report renders word and text itself.",
  "Some(AuditStatus::Satisfied) => (\"satisfied\", None),",
  "smell")
f("DUP", "tool-run", "audit status of an operation that did not run", "crates/forge-app/src/audit.rs:200",
  [T+"audit.rs:55"],
  "forge-app maps OpOutcome::Usage/Failed/Unserved and missing operations to AuditStatus itself while forge-tools owns of_refusal/of_unavailable.",
  "OpOutcome::Usage(u) => return Err(AuditStatus::Unavailable(u.to_string())),",
  "smell")
f("DUP", "tool-resolution-provision", "remembered failure of a provision error", T+"resolve.rs:181",
  [T+"provision.rs:267"],
  "Unavailable::from_provision builds InstallFailure{kind,text} by hand, as ProvisionError::remembered does.",
  "failure: InstallFailure { kind: other.note_kind(), text: other.to_string() },",
  "smell")
f("DUP", "tool-resolution-provision", "whether a tool has a pinned source", T+"provision/path.rs:58",
  [T+"resolve.rs:395", "crates/forge-app/src/hook/cache.rs:253"],
  "The same matches!(SourceSpec::Pinned) test in three places; path_dirs also re-decides exposure that hook/cache.rs decides.",
  "s.provision.is_some() && s.sources.iter().any(|src| matches!(src, SourceSpec::Pinned))",
  "drift")
f("DUP", "tool-resolution-provision", "pinned tools among tools", T+"provision.rs:643",
  [T+"provision.rs:628"],
  "ensure_all re-filters the pinned tools with its own filter_map instead of pinned().",
  "for pin in wanted.into_iter().filter_map(|id| self.specs.get(id)?.provision.as_ref()) {",
  "smell")
f("DUP", "tool-resolution-provision", "placeholder values of a pinned package", "crates/forge-app/src/servers.rs:388",
  [T+"provision.rs:704"],
  "mcp_entry recomputes package/version/runtime of a pin with its own replace-based fill.",
  "let fill = |w: &str| vars.iter().fold(w.to_owned(), |t, (k, v)| t.replace(&format!(\"{{{k}}}\"), v));",
  "drift")
f("DUP", "paths-files", "entries of a directory matching a one-segment glob", T+"serve.rs:74",
  [T+"launch.rs:142", "crates/forge-app/src/environments.rs:221"],
  "Sorted read_dir filtered by a one-name glob written three times, with different dialects (Hidden::Matched vs Dialect::FILES).",
  "names.sort(); next.extend(names.into_iter().map(|n| dir.join(n)));",
  "drift", "a kept_by glob `{environment.packages}/.*.pth`: launch::identities (hidden skipped) matches nothing")
f("DUP", "project-facts", "place of an environment for notes", "crates/forge-app/src/activate.rs:56",
  [T+"unit.rs:37"],
  "activate renders an environment's place as its root only; EnvironmentRecord::place adds 'run by <launch>' and found_by.",
  "place: env.strip_prefix(root).unwrap_or(env).display().to_string(),",
  "smell")
f("DUP", "tool-resolution-provision", "whether an invocation may download", "crates/forge-app/src/apply/mod.rs:203",
  [T+"provision.rs:76"],
  "forge apply branches on env.downloads()==Off again instead of the NetPolicy fixed once (06.96).",
  "if ctx.world.env.downloads() == Switch::Off {",
  "smell")
f("DUP", "documents-config", "whether a module imports a path", T+"config/dialect.rs:711",
  [T+"config/dialect.rs:534"],
  "imports() decides by text (starts_with import / contains require( and the path) while import_paths uses the syntax tree.",
  "(t.starts_with(\"import \") || t.contains(\"require(\")) && t.contains(path.trim_start_matches(\"./\"))",
  "drift", "a comment line `// import from ./.forge/tools/eslint.config.mjs`: removal drops it")
f("DUP", "tool-resolution-provision", "executable of a launched package pin", T+"provision.rs:387",
  [T+"provision.rs:590"],
  "`dir/bin/<binary>` spelled twice.",
  "return Ok(dir.join(\"bin\").join(&p.binary));",
  "smell")
f("DUP", "state-cache", "answer kept under a key", T+"versions.rs:91",
  [T+"versions.rs:107"],
  "get() repeats answer()'s body then parses.",
  "st.counter += 1; let now = st.counter; let e = st.entries.get_mut(…)?; e.used = now;",
  "smell")
f("DUP", "documents-config", "value at a key path of a document", T+"config/dialect.rs:192",
  [T+"config/dialect.rs:108", T+"config/mod.rs:59", T+"config/mod.rs:568", "crates/forge-core/src/keypath.rs:94"],
  "The try_fold key walk is inlined four times in config.",
  "table.iter().try_fold(doc, |at, k| at.get(k))",
  "smell")
f("DUP", "tool-run", "named groups of a regex match", T+"config/mod.rs:378",
  [T+"read/lines.rs:12"],
  "code_place inlines lines::fields_of's capture_names loop.",
  ".capture_names().flatten().filter_map(|n| c.name(n).map(|m| (n.to_owned(), m.as_str().to_owned())))",
  "smell")
f("DUP", "tool-run", "field lookup defaulting to empty", T+"read/lines.rs:23",
  [T+"audit.rs:17", T+"read/mod.rs:202"],
  "Same placeholder closure in three places.",
  "move |n| Some(fields.get(n).cloned().unwrap_or_default())",
  "smell")
f("DUP", "tool-resolution-provision", "marker of a completed install", T+"provision.rs:39",
  ["crates/forge-app/src/pack/install.rs:27"],
  "Same `.forge-installed` literal defined twice.",
  "pub const MARKER: &str = \".forge-installed\";  vs  const INSTALLED_MARKER: &str = \".forge-installed\";",
  "smell")

# ---------------- DEAD ----------------
f("DEAD", "report-status", "status line of an audit status", T+"audit.rs:40", ["crates/forge-app/src/report/sources/rules.rs:197"],
  "AuditStatus::line has no caller.", "pub fn line(&self) -> String {", "smell")
f("DEAD", "tool-resolution-provision", "note of a provision error", T+"provision.rs:261", ["crates/forge-app/src/apply/mod.rs:228"],
  "ProvisionError::note has no caller (apply builds its own note).", "pub fn note(&self, tool: &ToolId) -> Note {", "smell")
f("DEAD", "tool-resolution-provision", "tool a resolution note is about", T+"resolve.rs:136", [],
  "Unavailable::tool has no caller in any crate.", "pub fn tool(&self) -> Option<&ToolId> {", "smell")
f("DEAD", "tool-resolution-provision", "note subject of a resolved tool", T+"resolve.rs:713", [],
  "ResolvedTool::subject has no caller in any crate.", "pub fn subject(&self) -> NoteSubject {", "smell")
f("DEAD", "notes-text-output", "words of a network policy", T+"provision.rs:722", [],
  "No NetPolicy is formatted anywhere; the Display hand-copies the serde words.", "NetPolicy::CacheOnly(Offline::HotPath) => f.write_str(\"cache-only (hot-path)\"),", "smell")

# ---------------- COMPAT ----------------
f("COMPAT", "tool-resolution-provision", "PATH directory of a pin linked", T+"provision/path.rs:34", [],
  "Code removes what 'an earlier layout left' at the PATH directory path: compatibility with a previous on-disk layout.",
  "// Anything else at the directory's path (a link or a file an earlier layout left) gives way to it.\nif fs::symlink_metadata(&dir).is_ok_and(|m| !m.is_dir()) { fs::remove_file(&dir)…",
  "smell")

# ---------------- INV4 ----------------
f("INV4", "documents-config", "ESLint flat config dialect", T+"config/dialect.rs:504", [T+"config/dialect.rs:563"],
  "A tool-named dialect (ESLint flat config) with JavaScript module syntax knowledge (module.exports, require, import forge) lives in an engine crate; the next tool of this kind needs Rust.",
  "pub struct EslintFlatDialect;  let cjs = text.contains(\"module.exports\");",
  "smell")

# ---------------- DOC ----------------
f("DOC", "documents-config", "config dialect editing", T+"config/dialect.rs:1", [T+"config/dialect.rs:451", T+"config/dialect.rs:484", T+"config/dialect.rs:575", T+"config/dialect.rs:637"],
  "Module doc says dialects edit 'by its syntax tree, never by searching the text'; YAML include/remove and ESLint include/remove search and match text lines.",
  "let block_root = doc.is_object() && !text.trim_start().starts_with('{');  let Some(i) = lines.iter().position(|l| *l == line)",
  "smell")
f("DOC", "tool-resolution-provision", "provenance of a resolved executable", T+"resolve.rs:491", [T+"resolve.rs:30"],
  "Provenance is documented as never worked out from a path, but a `path` source sets Pin from the path prefix (and its version is then asked, not the pin's).",
  "let from_forge = exe.starts_with(self.home().path_root());",
  "smell")
f("DOC", "tool-run", "timeout of an operation run", T+"ops.rs:129", [T+"provided.rs:54", T+"served.rs:77"],
  "OpInputs.timeout is documented as 'from the run's policy'; providers pass a module const and the served ask falls back to another const.",
  "/// The timeout, from the run's policy.   timeout: Some(LIMIT),",
  "smell")

# ---------------- DR5 / NAME ----------------
f("DR5", "tool-run", "operation call bound to a spec", T+"ops.rs:453", [T+"ops.rs:218"],
  "A resolved tool without a version, said impossible ('every tool with operations is driven'), is mapped to NoOperation, whose text claims an invalid rule.",
  ".ok_or_else(|| Refusal::NoOperation { tool: resolved.tool.clone(), op: call.op.clone() })?;  // version",
  "smell")
f("DR5", "tool-run", "usage error an output shows", T+"ops.rs:399", ["crates/forge-packs/src/load/support/tool.rs:265"],
  "Usage::Default ('Forge's default reading applies') and Usage::None behave the same: only Signature is read; no default reading exists.",
  "let Usage::Signature { exit, pattern } = &self.spec.usage else { return None; };",
  "smell")
f("NAME", "tool-resolution-provision", "config file a tool run is given", T+"resolve.rs:64", [T+"ops.rs:308", T+"config/mod.rs:141"],
  "ResolvedTool.personal_layer also holds Forge's own layer (run_layer); words() appends it under the personal layer's arg.",
  "personal_layer: crate::config::run_layer(spec, unit.root(), unit.dir()),",
  "smell")
f("NAME", "state-cache", "cross-run answer cache", T+"versions.rs:61", [T+"provided.rs:61", "crates/forge-app/src/environments.rs:293"],
  "VersionCache/versions() and Entry.version also keep providers' and environments' answers.",
  "st.entries.insert(key.to_owned(), Entry { version: text.to_owned(), used });",
  "smell")
f("NAME", "documents-config", "content of the personal layer", T+"config/mod.rs:518", [],
  "A tool with no layer file name is reported as RenderError::NoDialect ('has no config dialect') although it has one.",
  "let layer = personal_layer_path(spec, root, dir).ok_or_else(|| RenderError::NoDialect(spec.id.clone()))?;",
  "smell")

# ---------------- DR1 ----------------
f("DR1", "tool-resolution-provision", "items of a provided value", T+"provided.rs:34", [T+"served.rs:160", T+"resolve.rs:450"],
  "Ids in tool data (provided.from.tool/op, served.files, a launch's program word) are parsed at run time; a bad id silently gives nothing instead of a load error.",
  "let (Ok(tool), Ok(op)) = (ToolId::parse(&provided.from.tool), OpName::parse(&provided.from.op)) else { return Vec::new(); };",
  "smell")
f("DR1", "tool-run", "words of an operation call", T+"ops.rs:289", [T+"launch.rs:50", "crates/forge-packs/src/load/support/versions.rs:185"],
  "Template words stay strings: `{args}`, `{files}`, value words and mixed words are told apart by string matching at every call (and again in launch and load).",
  "\"{args}\" => …  \"{files}\" => …  _ if self.value_words(w).is_some() => out.extend(self.value_words(w).unwrap_or_default()),",
  "smell")
f("DR1", "documents-config", "values a key path gives", T+"read/json.rs:22", [],
  "Reader key paths are parsed at every read; an invalid one gives [] silently.",
  "KeyPath::parse(path).map(|p| …).unwrap_or_default()",
  "smell")

# ---------------- DR4 ----------------
f("DR4", "documents-config", "include list form", T+"config/dialect.rs:43", [T+"config/mod.rs:462", T+"config/mod.rs:545", T+"config/mod.rs:595"],
  "The model keeps `list: bool` and each call site converts it to ListForm.", "ListForm::of(inc.list)", "smell")
f("DR4", "documents-config", "config location found", T+"config/mod.rs:33", [T+"config/dialect.rs:68"],
  "FoundConfig.before is a bool for 'releases before the first range'; IncludeAt.key None means 'module import'.", "pub before: bool,  pub key: Option<&'a str>,", "smell")

# ---------------- DR9 ----------------
f("DR9", "documents-config", "config location of a tool for a directory", T+"config/mod.rs:81", [T+"config/mod.rs:463", T+"config/mod.rs:494"],
  "location() reads the disk directly while include_edits/owned_key_edits read through the caller's `read` view 'so nothing is read twice'.",
  "|| std::fs::read_to_string(&path).is_ok_and(|s| holds_part(&l.file, &s, &l.within));",
  "smell")

# ---------------- ERR ----------------
f("ERR", "state-cache", "install failure remembered", T+"provision.rs:417", [],
  "Every directory, lock and write error of the failure memory is ignored; a failure that cannot be remembered is retried every run without a note.",
  "if fs::create_dir_all(dir).is_err() { return; } … let _ = write_atomic(&path, &bytes);", "smell")
f("ERR", "tool-run", "report of a reader run", T+"sdk.rs:126", ["crates/forge-check/src/exec/action/once.rs:102"],
  "A report file that cannot be read becomes no report: the reader reads an empty text, so a tool that exits ok without writing it gives no findings and no note.",
  "Some(p) if reader.report != ReportFile::Output => std::fs::read_to_string(p).ok(),",
  "smell")
f("ERR", "documents-config", "include paths a project config names", T+"config/mod.rs:596", [T+"config/mod.rs:564"],
  "Dialect errors become an empty include list / no replaced-key warning.", "dialect.included(text, &at).unwrap_or_default()", "smell")
f("ERR", "documents-config", "new config document holding only an include", T+"config/dialect.rs:129", [],
  "A write error becomes an empty document that apply would create.", "self.write(&Value::Object(m)).unwrap_or_default()", "smell")
f("ERR", "tool-run", "bytes as the covering formatter leaves them", T+"format.rs:90", [],
  "A formatter that fails, is refused or unserved leaves the bytes unchanged with no note.",
  "OpOutcome::Ran(_) | OpOutcome::Usage(_) | OpOutcome::Failed(_) | OpOutcome::Unserved(_) => unchanged(),", "smell")

# ---------------- LIT ----------------
for at, ev, what in [
    (T+"provided.rs:17", "const LIMIT: Duration = Duration::from_secs(60);", "provider time limit"),
    (T+"served.rs:19", "const ASK_LIMIT: Duration = Duration::from_secs(60);", "served ask time limit"),
    (T+"resolve.rs:224", "const VERSION_TIMEOUT: Duration = Duration::from_secs(30);", "version question time limit"),
    (T+"provision.rs:85", "const INSTALL_TIMEOUT: Duration = Duration::from_secs(15 * 60);", "installer time limit (forge-app pack install uses 600 s for the same kind of run)"),
    (T+"versions.rs:57", "const ENTRIES: usize = 200;", "version cache size"),
]:
    f("LIT", "tool-run", what, at, ["crates/forge-check/src/policy.rs:246", "crates/forge-services/src/policy.rs:44"],
      "A number set as a module const in forge-tools, not in a policy value (DR13: numbers are policy).", ev, "smell")
f("LIT", "tool-run", "exit code of a tool run", T+"read/mod.rs:40", [T+"provided.rs:71", "crates/forge-check/src/exec/action/once.rs:136", "crates/forge-app/src/audit.rs:215"],
  "Each caller turns 'no exit code' into the sentinel -1.", "let status = out.code().unwrap_or(-1);", "smell")

# ---------------- SIZE ----------------
for at, what, n in [
    (T+"provided.rs:22", "items of a provided value", 70),
    (T+"provision.rs:528", "install of a package pin", 96),
    (T+"sdk.rs:73", "reading of a pack code's operation run", 91),
    (T+"served.rs:26", "output a server gives for an operation", 64),
]:
    f("SIZE", "tool-run", what, at, [], f"{n} code lines in one function.", "", "smell")

# ---------------- VIS ----------------
VIS = [
 ("audit.rs:50", "AuditStatus::of_unavailable"), ("audit.rs:95", "cut"), ("config/dialect.rs:43", "ListForm::of"),
 ("config/mod.rs:141", "run_layer"), ("config/mod.rs:160", "forge_layer"), ("config/mod.rs:177", "personal_layer"),
 ("config/mod.rs:195", "same_path"), ("config/mod.rs:200", "holds"), ("config/mod.rs:270", "merge"),
 ("ops.rs:77", "Refusal::note_kind"), ("ops.rs:267", "BoundOp::args"), ("ops.rs:272", "BoundOp::decl"), ("ops.rs:395", "BoundOp::usage_error"),
 ("output.rs:8", "strip_ansi"), ("output.rs:34", "ToolOutput::of"), ("provision.rs:45", "platform_keys"),
 ("provision.rs:247", "ProvisionError::note_kind"), ("provision.rs:349", "Provisioner::net"), ("provision.rs:354", "Provisioner::home"),
 ("provision.rs:442", "Provisioner::state"), ("provision/path.rs:17", "Provisioner::link_path_dirs"),
 ("read/json.rs:21", "values"), ("read/json.rs:26", "text"), ("read/json.rs:60", "document"), ("read/json.rs:89", "items"),
 ("read/mod.rs:110", "Hit::located"), ("read/mod.rs:125", "Hit::whole"), ("resolve.rs:149", "Unavailable::note_kind"),
 ("resolve.rs:312", "ToolResolver::versions"), ("resolve.rs:322", "ToolResolver::net"), ("runner.rs:31", "SearchPath::dirs"), ("runner.rs:36", "SearchPath::find"),
 ("served.rs:172", "output"), ("spec.rs:24", "ToolSpecs::from_tools"), ("unit.rs:70", "environments_of"),
 ("versions.rs:91", "VersionCache::get"), ("versions.rs:102", "VersionCache::put"), ("versions.rs:137", "VersionCache::save"), ("versions.rs:150", "version_in"),
]
for at, name in VIS:
    f("VIS", "tool-run", name, T+at, [], f"`{name}` is pub but has no caller outside forge-tools (workspace grep); pub(crate) suffices (unreachable_pub, DR16).", "pub fn", "smell")

with open(OUT, "w") as fh:
    for x in F:
        fh.write(json.dumps(x) + "\n")
print(len(F))
