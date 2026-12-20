import json
F=[]
def f(code,family,concept,at,others,what,evidence,severity,input_="",gap="G14"):
    F.append(dict(code=code,family=family,concept=concept,at=at,others=others,what=what,evidence=evidence,severity=severity,input=input_,verdict="confirmed",gap=gap))
f("DUP","project-facts","dependency version (known or unreadable)","crates/forge-model/src/deps.rs:21",["crates/forge-sdk/src/version.rs:12"],
 "Two DepVersion enums answer the same question with identical satisfies(); the model's names its second variant Unreadable, the SDK's Unknown, and their Display texts differ.",
 "model: DepVersion::Unreadable => f.write_str(\"an unreadable version\") / sdk: DepVersion::Unknown => f.write_str(\"unknown\")","drift",
 "an unreadable version is shown as 'an unreadable version' in a reason, as 'unknown' through the SDK type")
f("DUP","project-facts","dependency a form reads (port types)","crates/forge-model/src/ports.rs:184",["crates/forge-sdk/src/ecosystem.rs:18","crates/forge-sdk/src/ecosystem.rs:26","crates/forge-sdk/src/ecosystem.rs:41","crates/forge-model/src/ports.rs:214","crates/forge-model/src/ports.rs:225"],
 "The form/lock-reader result is typed twice: forge-model ports (FormInput Value|Text, Declared Range|Exact|Unreadable, FormEntry, Locked{version: String}) and forge-sdk ecosystem (FormInput{value}, Declared{version: DepVersion}, Locked{version: DepVersion}); forge-sdk/src/ecosystem.rs:208-260 converts one into the other, re-wrapping Text as Value::String and turning a known version back into a string.",
 "Locked { name: l.name, version: v.to_string() }  ...  DepVersion::Unknown => None","drift")
f("DEAD","project-facts","declared range of a dependency","crates/forge-model/src/ports.rs:195",["crates/forge-model/src/deps.rs:342","crates/forge-model/src/ports.rs:205","crates/forge-sdk/src/ecosystem.rs:210"],
 "Declared::Range is never constructed: the only producer, forge-sdk's declared(), maps Known→Exact and Unknown→Unreadable, so the Range arms of lowest() and Display are dead; the range travels in FormEntry.range instead.",
 "fn declared(v: &DepVersion) -> forge_model::ports::Declared { match v { DepVersion::Known(v) => ...Declared::Exact(v.clone()), DepVersion::Unknown => ...Declared::Unreadable } }","smell")
f("DUP","project-facts","version a lock resolves","crates/forge-model/src/deps.rs:251",["crates/forge-sdk/src/ecosystem.rs:251","crates/forge-core/src/version.rs:33"],
 "A locked version crosses the port as text and is re-read with Version::coerce, which keeps only the numeric parts: a locked pre-release loses its pre-release tag.",
 "DepVersion::Known(v) => Some(Locked { name: l.name, version: v.to_string() }) ... dep.version = Version::coerce(version).map_or(DepVersion::Unreadable, DepVersion::Known);","defect",
 "a lock resolving pkg 1.0.0-rc.1: the lock-reader gives Known(1.0.0-rc.1); the project facts hold 1.0.0, so a condition 'pkg >=1.0.0' holds although the installed version is below it")
f("DUP","tool-resolution-provision","tool configured for a unit","crates/forge-app/src/wiring.rs:364",["crates/forge-app/src/hook/runtime/planning.rs:244","crates/forge-check/src/tools.rs:104"],
 "Two structs named ToolsConfigured in forge-app implement forge_model::ToolConfigs with the same body (planning's also records answers); forge-check's ToolBench::configured answers the same question with is_some_and instead of is_none_or.",
 "wiring/planning: self.specs.get(tool).is_none_or(|s| forge_tools::config::configured(s, self.root, unit_dir)) / check: self.spec(tool).is_some_and(|s| forge_tools::config::configured(s, self.root, unit))","drift",
 "a tool id with no spec in the table: the plan counts it configured (true), the run's ToolBench says not configured (false)")
f("DUP","tool-run","running a tool operation through its reader","crates/forge-tools/src/sdk.rs:73",["crates/forge-check/src/exec/action/tool.rs:21","crates/forge-tools/src/sdk.rs:169","crates/forge-check/src/exec/action/tool.rs:223","crates/forge-tools/src/sdk.rs:199","crates/forge-check/src/exec/action.rs:204","crates/forge-tools/src/sdk.rs:206","crates/forge-check/src/exec/action/once.rs:121"],
 "The reader-driven run of an operation (work dir, placeholders, writes, report file, copies, read, keep codes) is implemented twice: forge-check tool_op/One and forge-tools PackTools::run for pack code; write_files and data_entry are line-for-line copies. They differ: the SDK path refuses WrittenFrom::Blocks, never sets the {dir}, {state_dir} or default {report} placeholders, ignores the reader's `each` grouping and drops no unresolved-import findings.",
 "check: (\"report\".to_owned(), report...) always inserted; sdk: match &r.report { ReportFile::Output => {} ... } / sdk: WrittenFrom::Blocks { .. } => return Ok(Some(\"...which pack code cannot\"))","drift",
 "a reader with writes: {from: blocks} or `each: dir`, called from pack code through the SDK: skipped with a note, or run once over all files; the same op run by a rule writes the blocks and runs per directory")
f("DUP","tool-run","which finding codes a reader keeps","crates/forge-tools/src/ops.rs:230",["crates/forge-check/src/exec/mod.rs:301","crates/forge-check/src/exec/action/once.rs:165"],
 "Two enums named Codes {Every, Only} with the same keeps() body, one over Vec, one over BTreeSet; once.rs applies both in sequence.",
 "Codes::Only(codes) => code.is_some_and(|c| codes.iter().any(|k| k == c)) / Codes::Only(codes) => code.is_some_and(|c| codes.contains(c))","drift")
f("DUP","paths-files","directory of a repository path","crates/forge-core/src/relpath.rs:69",["crates/forge-check/src/catalogue.rs:67","crates/forge-model/src/files.rs:231","crates/forge-tools/src/config/mod.rs:45","crates/forge-apply/src/desired/tools.rs:109","crates/forge-apply/src/setup/propose.rs:117","crates/forge-check/src/exec/action/tool.rs:111","crates/forge-check/src/exec/keys/tree.rs:152"],
 "dir_of is written 4 times as functions (core, check catalogue (pub, used by forge-app), model dirname, tools parent) and 4 times inline; core trims a trailing '/', the others do not.",
 "core: path.trim_end_matches('/').rsplit_once('/') / check catalogue: path.rsplit_once('/').map_or(\"\", |(d, _)| d)","drift",
 "path \"a/b/\": core dir_of → \"a\", catalogue dir_of and model dirname → \"a/b\"")
f("DUP","paths-files","directories at and above a path","crates/forge-core/src/relpath.rs:74",["crates/forge-model/src/units.rs:242","crates/forge-check/src/exec/files/forbidden.rs:161","crates/forge-app/src/servers.rs:335","crates/forge-check/src/exec/files/pair.rs:112","crates/forge-check/src/exec/files/related.rs:19","crates/forge-check/src/exec/keys/tree.rs:144"],
 "Walking up from a directory is written 7 times: core ancestors (self then parents then \"\"), model ancestors (parents then \"\", not self), forbidden ancestors (top-down, no self, no \"\"), app servers up (= core), and three hand loops in forge-check.",
 "model: dir.match_indices('/').map(|(i, _)| &dir[..i]).rev().chain(std::iter::once(\"\")) / forbidden: (1..parts.len()).map(|n| parts[..n].join(\"/\"))","drift",
 "dir \"a/b\": core → a/b, a, \"\"; model → a, \"\"; forbidden(\"a/b\") → a")
f("DUP","paths-files","repository path join","crates/forge-core/src/relpath.rs:84",["crates/forge-model/src/files.rs:220","crates/forge-tools/src/config/mod.rs:37","crates/forge-apply/src/setup/mod.rs:103"],
 "Joining a directory and a relative path is written 4 times; core drops empty and '.' segments, the copies concatenate.",
 "core: .filter(|s| !s.is_empty() && *s != \".\") / apply: if dir.is_empty() { rel.to_owned() } else { format!(\"{dir}/{rel}\") }","drift",
 "join(\"a\", \"\"): core → \"a\", apply setup → \"a/\"; join(\".\", \"x\"): core → \"x\", model/tools/apply → \"./x\"")
f("DUP","paths-files","repository path relative to a unit","crates/forge-check/src/exec/mod.rs:180",["crates/forge-check/src/exec/files.rs:52","crates/forge-check/src/exec/action/once.rs:39","crates/forge-check/src/run/jobs.rs:275","crates/forge-sdk/src/action.rs:171","crates/forge-model/src/units.rs:190"],
 "Stripping a unit directory from a repository path is written 6 times; rel_of answers None outside the unit, the others return the path unchanged, which then reads as a path inside the unit.",
 "rel_of: path.strip_prefix(&format!(\"{dir}/\")).map(str::to_owned) / jobs: path.strip_prefix(&format!(\"{unit_dir}/\")).unwrap_or(path)","drift",
 "unit \"pkg\", path \"src/a.py\" (outside it): rel_of → None; relative/in_unit/matches_patterns → \"src/a.py\", matched against the unit's patterns as if it were pkg/src/a.py")
f("DUP","paths-files","absolute path a command names","crates/forge-app/src/hook/decide/pre.rs:41",["crates/forge-guard/src/context.rs:74","crates/forge-app/src/hook/decide/events.rs:169"],
 "pre.rs absolute() and guard Context::absolute() are the same composition (relpath::resolve, else normalize_lexically(cwd.join)).",
 "forge_core::relpath::resolve(written, Some(&ctx.scope.cwd), home).unwrap_or_else(|| super::events::absolute_path(ctx, written))","drift")
f("DUP","guard-commands","shell quoting of a word","crates/forge-core/src/shell.rs:4",["crates/forge-app/src/servers.rs:441","crates/forge-app/src/exec.rs:93","crates/forge-app/src/activate.rs:171"],
 "POSIX quoting is written 4 times; servers' shell_word has a smaller safe set than core::shell::quote, exec.rs and activate.rs always quote.",
 "core safe: \"@%+=:,./_-\" / servers: matches!(c, '-' | '_' | '.' | '/' | '=' | ':' | ',' | '+' | '@')","drift",
 "word \"50%\": core → 50%, servers shell_word → '50%'")
f("DUP","notes-text-output","whole-word occurrence of an identifier","crates/forge-extensions/src/support/text.rs:11",["crates/forge-check/src/exec/files/related.rs:44","crates/forge-ecosystems/src/lsp.rs:264"],
 "Whole-word search is written in forge-check and forge-extensions (and a word-byte test in forge-ecosystems); extensions counts '$' as a word character, check does not.",
 "check: let word = |c: char| c.is_ascii_alphanumeric() || c == '_'; / extensions: c.is_ascii_alphanumeric() || c == '_' || c == '$'","drift",
 "text \"$foo\", name \"foo\": check has_word → true, extensions has_word → false")
f("DUP","paths-files","read a file that may be absent","crates/forge-app/src/project.rs:252",["crates/forge-capabilities/src/store.rs:128","crates/forge-sdk/src/files.rs:55","crates/forge-apply/src/write.rs:71","crates/forge-apply/src/actual.rs:49","crates/forge-apply/src/record.rs:373","crates/forge-app/src/hook/store.rs:150","crates/forge-capabilities/src/log.rs:100","crates/forge-ecosystems/src/lsp.rs:254"],
 "Absent-file-as-None reads are written 9 times with different treatment of directories and non-UTF-8; inside forge-apply, write.rs reads lossily while actual.rs errors.",
 "write.rs: Ok(Some(String::from_utf8_lossy(&b).into_owned())), NotFound | IsADirectory => Ok(None) / actual.rs: String::from_utf8(bytes).map_err(...)? / project.rs: only NotFound => Ok(None)","drift",
 "a non-UTF-8 file: apply write::current → lossy text, apply Actual → ReadError; a directory at the path: write::current → None, project::read_optional → Err")
f("DUP","packs-loading-model","template placeholders","crates/forge-core/src/template.rs:45",["crates/forge-packs/src/model/values.rs:240"],
 "forge-packs re-implements the {name} scanner instead of forge_core::template::placeholders; the copy does not treat {{…}} as literal, which core documents as the one reading of every template.",
 "packs: while let Some(start) = rest.find('{') { ... _ => rest = after } (no {{ case) / core: if template[s..].starts_with(\"{{\") { ... continue; }","drift",
 "text \"echo {{files}}\": packs placeholders → [\"files\"] (load treats the shell as receiving files), core placeholders/render → none (the run leaves it literal)")
f("DUP","paths-files","whether a path text is a glob","crates/forge-core/src/glob.rs:168",["crates/forge-packs/src/model/environment.rs:77"],
 "has_wildcard and is_pattern answer the same question with different character sets.",
 "core: pattern.contains(['*', '?', '[', '{']) / packs: path.contains(['*', '?', '['])","drift",
 "\"lib/{a,b}\": core → glob; packs is_pattern → literal directory")
f("DUP","tool-run","location line in tool output","crates/forge-tools/src/read/diagnostics.rs:13",["crates/forge-check/src/exec/shell.rs:107"],
 "Two engine regexes parse 'path:line[:col]: message'; tools requires a dotted path without spaces, check does not. Text parsing of third-party output belongs in tool data (DR8).",
 "tools: ^(?P<path>[^\\s:]+\\.[^\\s:]+):(?P<line>[0-9]+) / check: ^(?P<path>[^:\\s][^:]*?):(?P<line>[0-9]+)","drift",
 "\"Makefile:3: missing separator\": check → finding at Makefile:3; tools location_form → no location")
f("DUP","packs-loading-model","pack regular expression compiled at load","crates/forge-packs/src/model/values.rs:18",["crates/forge-packs/src/model/command.rs:46","crates/forge-packs/src/model/guard.rs:49"],
 "Pack regexes compile through Pattern (fancy_regex) except command.rs spec and guard.rs, which use the regex crate: the accepted syntax differs by field.",
 "values: fancy_regex::Regex::new(source) / command.rs: Regex::new(&s) (use regex::Regex)","drift",
 "a requirement `spec` pattern with a look-ahead \"==(?=\\d)\": refused at load; the same text in a grep pattern loads")
f("DUP","packs-loading-model","one value or a list","crates/forge-packs/src/wire/mod.rs:38",["crates/forge-packs/src/wire/mod.rs:54","crates/forge-packs/src/model/role_config.rs:187","crates/forge-packs/src/model/data.rs:154","crates/forge-sdk/src/types.rs:20"],
 "OneOrMany is defined in forge-packs wire and in forge-sdk types; the deserialize helper one_or_many is written three times in forge-packs (model files deserialize directly).",
 "role_config.rs/data.rs: fn one_or_many<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> { OneOrMany::deserialize(d)... }","smell")
f("DUP","packs-loading-model","glob list compiled at load","crates/forge-packs/src/model/files.rs:98",["crates/forge-packs/src/model/data.rs:53"],
 "Matching::deserialize and data.rs globs() compile a glob list with the same body.",
 "Vec::<String>::deserialize(d)?.iter().map(|g| Glob::new(g, Dialect::FILES).map_err(serde::de::Error::custom))","smell")
f("DR1","conditions-plan","file pattern list (glob, @role, !, /anchor)","crates/forge-check/src/exec/files/sets.rs:39",["crates/forge-packs/src/model/values.rs:98","crates/forge-check/src/exec/action/tool.rs:190"],
 "The pattern-list grammar packs parse at load into FilePattern is parsed again at run by forge-check's Globs::new from pack strings (pairs, forbidden, related lists); tool.rs compiles core Globs at run and drops a bad list silently.",
 "let entry = if let Some(role) = p.strip_prefix('@') { Entry::Role(...) } else if let Some(anchored) = p.strip_prefix('/') { ... } / Globs::new(pats, Dialect::FILES).unwrap_or_default()","drift","",
 "G13")
f("DR1","state-cache","key path of pack text","crates/forge-packs/src/model/values.rs:259",["crates/forge-check/src/exec/keys.rs:64","crates/forge-check/src/exec/files/sets.rs:260","crates/forge-check/src/exec/keys/ops.rs:98","crates/forge-check/src/exec/keys/ops.rs:133","crates/forge-check/src/exec/keys/ops.rs:159","crates/forge-model/src/deps.rs:332","crates/forge-model/src/doc.rs:11","crates/forge-tools/src/read/json.rs:22"],
 "forge-packs' KeyPath is the text as written; each consumer parses it with forge_core::keypath::KeyPath::parse at use, most dropping a parse error (.ok()); sets.rs:260 and doc.rs:11 are the same body.",
 "pub struct KeyPath(String); ... KeyPath::parse(key).ok()?.value(doc)","drift","","G13")
f("DUP","servers","LSP position to byte offset","crates/forge-ecosystems/src/lsp.rs:213",["crates/forge-sdk/src/lsp.rs:254","crates/forge-services/src/types/service/docs.rs:83"],
 "The UTF-16 line/character to byte offset conversion is written three times (and LSP edits applied twice: sdk edited(), services Docs::apply).",
 "ecosystems: col += c.len_utf16() / sdk: units = units.saturating_sub(c.len_utf16()) / services: units += ch.len_utf16()","drift")
f("DUP","servers","JSON value as a list","crates/forge-sdk/src/lsp.rs:356",["crates/forge-ecosystems/src/lsp.rs:307"],
 "ecosystems as_array is a copy of the public forge_sdk::lsp::list it already depends on.",
 "match v { Value::Array(a) => a.clone(), Value::Null => Vec::new(), other => vec![other.clone()] }","smell")
f("DUP","sdk","change a run judges","crates/forge-sdk/src/action.rs:210",["crates/forge-check/src/functions/mod.rs:86","crates/forge-extensions/src/support/mod.rs:130"],
 "Coverage → Option<Change> is a From impl in the SDK and is re-written as a borrowing accessor in forge-check and forge-extensions.",
 "match &self.request.change { Coverage::Whole => None, Coverage::Change(c) => Some(c) }","smell")
f("DUP","sdk","core severity as the SDK's","crates/forge-check/src/exec/action/code.rs:170",["crates/forge-tools/src/sdk.rs:156","crates/forge-tools/src/sdk.rs:219","crates/forge-sdk/src/action.rs:35","crates/forge-sdk/src/action.rs:503"],
 "SDK → core conversions are From impls in forge-sdk; core → SDK (Severity, NoteKind) are inline matches in forge-check and forge-tools.",
 "Severity::Error => forge_sdk::action::Severity::Error, Severity::Advice => forge_sdk::action::Severity::Advice","smell")
f("DUP","packs-loading-model","id segment syntax","crates/forge-core/src/ids.rs:93",["crates/forge-packs/src/ids.rs:55"],
 "is_segment is copied byte for byte from forge-core into forge-packs.",
 "!b.is_empty() && b[0].is_ascii_lowercase() && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')","drift")
f("DUP","paths-files","executable file test","crates/forge-core/src/fs.rs:58",["crates/forge-app/src/exec.rs:123","crates/forge-guard/src/context.rs:30"],
 "is_executable exists in forge-core and is copied in forge-app and forge-guard.",
 "std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)","smell")
f("DUP","tool-resolution-provision","first version in a text","crates/forge-tools/src/versions.rs:150",["crates/forge-core/src/version.rs:33"],
 "version_in (regex x.y[.z]) and Version::coerce (first N[.N[.N]]) both read a version out of loose text; they disagree on a lone number.",
 "tools: regex::Regex::new(r\"(\\d+)\\.(\\d+)(?:\\.(\\d+))?\") / core: parts.resize(3, 0)","drift",
 "\"node 22\": Version::coerce → 22.0.0, version_in → None")
f("DUP","state-cache","exclusive lock file","crates/forge-core/src/release.rs:41",["crates/forge-app/src/hook/store.rs:182"],
 "The session store opens its lock file with the same OpenOptions sequence as core release::lock_file.",
 "OpenOptions::new().create(true).truncate(false).write(true).open(&path)","smell")
f("DUP","servers","short digest of a path","crates/forge-core/src/world/home.rs:33",["crates/forge-services/src/socket.rs:22"],
 "RepoId::of_physical_path and the socket address both take sha256 of the path bytes and print its first 8 bytes in hex.",
 "let digest = Sha256::digest(path.as_os_str().as_encoded_bytes()); hex(&digest[..8])","smell")
f("DUP","packs-loading-model","pack and its enclosing packs","crates/forge-core/src/ids.rs:248",["crates/forge-app/src/apply/tour.rs:40"],
 "tour.rs with_parents re-derives PackId::ancestors on strings.",
 "while let Some((parent, _)) = at.rsplit_once('/') { out.push(parent.to_owned()); at = parent; }","smell")
f("DUP","packs-loading-model","owning pack of an item","crates/forge-packs/src/model/mod.rs:47",["crates/forge-check/src/run/unit_data.rs:122"],
 "unit_data pack_of re-writes Owner::pack.",
 "match &rule.provenance.owner { Owner::Pack(p) => Some(p), Owner::Project => None }","smell")
f("DUP","hooks-session","deny decision","crates/forge-app/src/hook/decide/pre.rs:27",["crates/forge-app/src/hook/decide/agents.rs:11"],
 "Two deny() helpers in sibling decide modules build the same Decision.",
 "Decision::of(Response::Pre(Pre::Deny(reason.into())))","smell")
f("DUP","notes-text-output","JSON string quoting","crates/forge-app/src/check.rs:427",["crates/forge-extensions/src/typescript/test_runners/edit.rs:220"],
 "quoted() is the same one-liner in forge-app and forge-extensions, with the serialisation error turned into an empty string.",
 "serde_json::to_string(s).unwrap_or_default()","smell")
f("ERR","state-cache","poisoned lock policy","crates/forge-core/src/glob.rs:80",["crates/forge-services/src/rpc.rs:127","crates/forge-tools/src/versions.rs:93","crates/forge-services/src/types/service/connections.rs:92","crates/forge-check/src/tools.rs:74","crates/forge-model/src/files.rs:187"],
 "A poisoned mutex is recovered with PoisonError::into_inner at 18 sites and treated as absent with .ok() at others; the rpc reader then drops the waiter of a response.",
 "waiting.lock().ok().and_then(|mut w| w.remove(&id)) / self.table.lock().unwrap_or_else(std::sync::PoisonError::into_inner)","smell","","G12")
json.dump(F,open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/sw1/findings.json','w'),indent=1)
print(len(F))
