import json
C=[]
def c(code,family,concept,at,others,what,evidence,severity,inp=""):
    d={"code":code,"family":family,"concept":concept,"at":at,"others":others,"implementations":[at]+others,
       "what":what,"evidence":evidence,"severity":severity,"verdict":"confirmed","gap":"G1"}
    if inp: d["input"]=inp
    C.append(d)

c("DUP","documents-config","format of a file by its name",
  "crates/forge-packs/src/model/values.rs:315",
  ["packs/code/data/config-formats.yaml:1","crates/forge-check/src/exec/keys/tree.rs:102","crates/forge-check/src/exec/files/sets.rs:254","crates/forge-packs/src/model/tool_config.rs:40","crates/forge-sdk/src/action.rs:265","crates/forge-packs/src/load/cond.rs:322"],
  "Spec 03.59 makes the config-formats data the owner of a file's format by name (`*.json: jsonc`). The engine also hard-codes the table in DataFormat::from_extension (`.json` -> strict Json, no `.json5`, no `.npmrc`), DialectKind::of_file (`.json` -> JSONC, no ini) and ConfigPlace::read (`.toml` else strict JSON). Key conditions (cond.rs:322) use from_extension, so they read `.json` strictly; files enforcements (sets.rs:255) patch Json->Jsonc locally; keys rules use the data. Same file, three answers.",
  "cond.rs:322 `k.format.or_else(|| DataFormat::from_extension(&file))`; values.rs:319 `\"json\" => DataFormat::Json`; sets.rs:256 `DataFormat::Json => DataFormat::Jsonc`; config-formats.yaml `\"*.json\": jsonc`",
  "defect","tsconfig.json `{ // strict\\n \"compilerOptions\": {\"strict\": true}}`: a when `{key: {file: tsconfig.json, at: compilerOptions.strict, equals: true}}` is false (KeyFound::Unparsable, strict JSON), while a keys rule on the same file (config-formats -> jsonc) and a files key_value read `true`")

c("DUP","documents-config","settings a tool's config place holds (table of a shared file)",
  "crates/forge-sdk/src/action.rs:259",["crates/forge-tools/src/config/mod.rs:54"],
  "Pack code reads a config location's table with ConfigPlace::read (`.toml` -> toml_doc, anything else strict serde_json); forge-tools decides the same location holds the table with holds_part via DialectKind (JSONC for .json/.jsonc, YAML for .yaml). The two answer differently for a JSONC or YAML file holding the table.",
  "action.rs:265 `if self.file.ends_with(\".toml\") { toml_doc::parse } else { serde_json::from_str(text).ok()? }`; config/mod.rs:57 `DialectKind::of_file(file).and_then(|k| k.dialect().read(text).ok())`",
  "drift","location `{file: package.json, table: eslintConfig}` with a trailing comma in package.json: forge-tools finds the config (JSONC parses), ConfigPlace::read gives None to pack code")

c("DUP","notes-text-output","byte offset of an LSP position",
  "crates/forge-services/src/types/service/docs.rs:83",["crates/forge-sdk/src/lsp.rs:253","crates/forge-ecosystems/src/lsp.rs:213"],
  "Three converters of an LSP {line, character} (UTF-16 units) to a byte offset: relay documents' `offset` (also UTF-8 when the server chose it), the SDK's formatting `edited` closure, and ecosystems `index_of`. They agree today on clamping and surrogate rounding; nothing keeps them so, and only one handles the utf-8 encoding.",
  "docs.rs:83 `fn offset(text: &str, pos: &Value, utf8: bool)`; lsp.rs(sdk):253 `let offset = |p: &Value| -> Option<usize>`; lsp.rs(eco):213 `pub(crate) fn index_of(text: &str, pos: Pos) -> usize`",
  "drift")

c("DUP","tool-run","a Forge diagnostic from an LSP diagnostic",
  "crates/forge-ecosystems/src/lsp.rs:316",["crates/forge-tools/src/served.rs:194"],
  "The type service's diagnostics (ecosystems `diagnostic`) and a served operation's output (served.rs) each convert an LSP diagnostic (range.start +1, code string/number, message). They differ: ecosystems joins every message line with a space and gives no code as None; served.rs keeps only the first line and gives no code as an empty string.",
  "lsp.rs:328 `.split('\\n').collect::<Vec<_>>().join(\" \")`; served.rs:194 `d[\"message\"].as_str().unwrap_or_default().lines().next()`",
  "drift","LSP diagnostic message \"Argument of type 'X'\\n  is not assignable to 'Y'\": type-service diagnostic says \"Argument of type 'X'   is not assignable to 'Y'\", a served operation's line says \"Argument of type 'X'\"")

c("DUP","tool-run","JSON template filled with placeholder values",
  "crates/forge-tools/src/served.rs:247",["crates/forge-services/src/types/config.rs:200","crates/forge-services/src/types/config.rs:230"],
  "Two walkers fill `{name}` placeholders inside a JSON value, each with its own copy of the lone-placeholder test (`strip_prefix('{')...strip_suffix('}')...!contains`), outside forge-core::template which claims to be the one reading of `{name}`. Semantics differ: served.rs turns a lone numeric value into a number and splices `{diagnostics}` in lists; config.rs drops a key whose value is missing and splices list values.",
  "served.rs:250 `let lone = s.strip_prefix('{').and_then(|r| r.strip_suffix('}')).filter(|n| !n.contains(['{', '}']));`; config.rs:231 `s.strip_prefix('{').and_then(|s| s.strip_suffix('}')).filter(|n| !n.contains(['{', '}']))`",
  "drift","template \"{line}\" with line=3: served gives the number 3; config.rs's render gives the string \"3\"")

c("INV7","hooks-session","Claude Code's status line input read",
  "crates/forge-app/src/hook/statusline.rs:17",["crates/forge-app/src/host/wire.rs:208"],
  "Claude Code's statusline JSON (`session_id`, `workspace.current_dir`, `cwd`) is parsed in hook/statusline.rs, outside the host module that ARCHITECTURE INV7 makes the only knower of Claude Code's JSON; it re-does wire.rs's cwd rule (absolute only) by hand.",
  "statusline.rs:17 `let v: Value = serde_json::from_slice(input).unwrap_or_default(); let cwd = v[\"workspace\"][\"current_dir\"].as_str().or_else(|| v[\"cwd\"].as_str())`",
  "drift")

c("INV7","capabilities","hook input read by capability triggers",
  "crates/forge-capabilities/src/triggers.rs:119",["crates/forge-capabilities/data/triggers.yaml:1","crates/forge-app/src/hook/decide/events.rs:29","crates/forge-capabilities/src/digest.rs:104"],
  "forge-capabilities reads Claude Code's raw hook JSON (HookCall.input = Envelope.raw) by dot paths and names Claude Code events and tools (UserPromptSubmit, TaskUpdate, TodoWrite, ExitPlanMode, Agent, Bash, tool_input.*) in its embedded triggers.yaml; it also owns Claude Code's own message prefixes (is_claude_code_message), which host/wire.rs and host/transcript.rs import. INV7 puts hook JSON and tool names only in forge-app's host module.",
  "events.rs:29 `HookCall { event: &ctx.env.claude_event, tool: ..., input: &ctx.env.raw }`; triggers.yaml `tools: [TaskUpdate] match: tool_input.status: in_progress`",
  "drift")

c("INV7","apply-writing","Claude Code settings and MCP entry shapes",
  "crates/forge-apply/src/desired/mod.rs:331",["crates/forge-app/src/servers.rs:416","crates/forge-app/src/pipeline.rs:145","crates/forge-app/src/hook/review.rs:180"],
  "Claude Code's settings keys (`permissions.ask/allow/deny`, `hooks.<event>`, `mcpServers`, `enabledMcpjsonServers`, `sandbox.*`), the `.mcp.json` entry shape (`command`, `args`, `alwaysLoad`), the user settings' `enabledPlugins` and the Agent tool's `subagent_type` are written or read in forge-apply desired, forge-app servers.rs, pipeline.rs and hook/review.rs, outside the host module.",
  "desired/mod.rs:331 `KeyPath::new([\"mcpServers\", name.as_str()])`; servers.rs:416 `json!({\"command\": \"sh\", \"args\": [\"-c\", command], \"alwaysLoad\": true})`; pipeline.rs:151 `tree.to_value().get(\"enabledPlugins\")`",
  "drift")

c("DUP","hooks-session","MCP tool name `mcp__<server>__<tool>`",
  "crates/forge-app/src/host/wire.rs:74",["crates/forge-app/src/host/hooks.rs:95","crates/forge-apply/src/desired/mod.rs:334","crates/forge-guard/src/permission.rs:137"],
  "The MCP tool-name wire shape is parsed in wire.rs (`strip_prefix(\"mcp__\")`, split on `__`), produced in hooks.rs matchers and desired/mod.rs permissions, and matched again in forge-guard's permission rules (`strip_prefix(rt)...starts_with(\"__\")`). Four places, two crates, no shared function.",
  "wire.rs:75 `name.strip_prefix(\"mcp__\")?`; hooks.rs:95 `format!(\"mcp__{}__{t}\", s.server)`; desired/mod.rs:334 `format!(\"mcp__{name}\")`; permission.rs:137 `tool.strip_prefix(rt.as_str()).is_some_and(|r| r.starts_with(\"__\"))`",
  "drift")

c("DUP","notes-text-output","JSON-RPC message of an answer or notification",
  "crates/forge-sdk/src/types.rs:500",["crates/forge-services/src/types/service/relay.rs:48","crates/forge-services/src/types/service/relay.rs:84","crates/forge-services/src/types/service/relay.rs:112","crates/forge-services/src/types/service/relay.rs:140"],
  "JsonRpc (forge-sdk) is the Wire that writes JSON-RPC 2.0 messages and answers, yet relay.rs builds the same `{\"jsonrpc\":\"2.0\",\"id\",\"result\"}` and notification objects by hand four times (only JsonRpc::error is reused).",
  "types.rs:513 `json!({\"jsonrpc\": \"2.0\", \"id\": id, \"result\": result})`; relay.rs:112 `json!({\"jsonrpc\": \"2.0\", \"id\": id, \"result\": result})`; relay.rs:48 `json!({\"jsonrpc\": \"2.0\", \"method\": method, \"params\": params})`",
  "drift")

c("DUP","servers","Content-Length frame written",
  "crates/forge-services/src/rpc.rs:55",["crates/forge-services/src/child.rs:77","crates/forge-services/src/child.rs:51","crates/forge-services/src/rpc.rs:63"],
  "The LSP frame header is written in rpc::write_frame and again in child::Input::send; a JSON line is written in rpc::write_line and again in child::Input::send (writeln) and mcp/proxy.rs send. Same framing owned twice in one crate.",
  "rpc.rs:57 `write!(w, \"Content-Length: {}\\r\\n\\r\\n\", body.len())`; child.rs:77 `Framing::Frame => write!(w, \"Content-Length: {}\\r\\n\\r\\n{body}\", body.len())`",
  "drift")

c("DUP","servers","one JSON-line request and its answer on a socket",
  "crates/forge-services/src/socket.rs:111",["crates/forge-services/src/socket.rs:140","crates/forge-services/src/types/client.rs:279"],
  "call_while and opened each connect, set timeouts, write one JSON line and read one line back with the same error mapping; types/client.rs relay does it a third time by hand (rpc::write_line + read_line + from_str) with ServiceError instead of CallError.",
  "socket.rs:120 and :148 `let mut line = serde_json::to_vec(request).map_err(|e| CallError::Unreadable(e.to_string()))?; line.push(b'\\n');`; client.rs:283 `crate::rpc::write_line(&mut to_service, &serde_json::json!(req))`",
  "drift")

c("DEAD","servers","JSON-line request server loop",
  "crates/forge-services/src/socket.rs:168",["crates/forge-services/src/types/service/connections.rs:146"],
  "`pub fn serve_lines` has no caller in the workspace; the type service serves its JSON lines with its own loop in connections.rs serve (same read_line/skip blank/from_str/answer/write shape). The README still lists it.",
  "socket.rs:168 `pub fn serve_lines<Q, A>(stream: UnixStream, mut answer: impl FnMut(Q) -> A, unreadable: impl Fn(String) -> A)`; grep finds no caller",
  "smell")

c("DUP","servers","control request and ping answer shapes",
  "crates/forge-services/src/control.rs:16",["crates/forge-services/src/types/mod.rs:42","crates/forge-services/src/control.rs:25","crates/forge-services/src/types/mod.rs:123"],
  "`{\"op\":\"ping\"}` / `{\"op\":\"stop\"}` are declared twice (control::Control and types::Request::Ping/Stop), and the ping answer's status twice (control::Health {pid, fingerprint, notes} read out of types::Status). A field renamed in Status silently breaks control::ping.",
  "control.rs:15 `#[serde(tag = \"op\", rename_all = \"kebab-case\")] pub enum Control { Ping, Stop }`; types/mod.rs:41 same tag with `Ping` and `Stop` variants",
  "drift")

c("DUP","state-cache","JSON state file read and written",
  "crates/forge-app/src/hook/store.rs:139",["crates/forge-tools/src/provision.rs:412","crates/forge-tools/src/versions.rs:79","crates/forge-tools/src/versions.rs:137","crates/forge-services/src/start.rs:59","crates/forge-model/src/ports.rs:100"],
  "Five readers/writers of Forge's own JSON state files, each with its own error, lock and atomicity policy: hook store (typed error on a corrupt file, 0600, write_atomic_mode), tool failures (corrupt = none, own lock file), version cache (corrupt = none, no lock), supervision record (corrupt = never started), repository memory (own aside+rename atomic write, no fsync, mode not kept). DR9 wants one reader per on-disk format.",
  "store.rs:148 `serde_json::from_slice(&bytes).map_err(|e| HookError::Stored{..})`; provision.rs:413 `fs::read(..).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()`; ports.rs:111 `let aside = dir.join(format!(\".memory.{}\", std::process::id()));`",
  "drift","the same truncated file `{\"a\":` is a hook error in the session store (read_json -> Err) and silently an empty state in versions.json, failures.json and a supervision record")

c("DUP","paths-files","atomic write of a file",
  "crates/forge-core/src/fs.rs:34",["crates/forge-model/src/ports.rs:108","crates/forge-services/src/socket.rs:38"],
  "MemoryFile::keep writes the repository memory aside and renames it itself instead of forge_core::fs::write_atomic: no fsync, no mode handling, a fixed aside name per pid; forge-model is the pure layer and calls std::fs directly.",
  "ports.rs:111 `std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&aside, bytes)); ... std::fs::rename(&aside, &self.path)`",
  "drift")

c("RACE","state-cache","version cache saved",
  "crates/forge-tools/src/versions.rs:137",["crates/forge-tools/src/versions.rs:79"],
  "VersionCache loads facts/versions.json once per process and writes its whole map back with no lock: two concurrent hook processes each lose the other's new entries (last writer wins). It also keeps environment paths, probe JSON (environments.rs:354) and provider stdout (provided.rs:62) under a field named `version` (NAME).",
  "versions.rs:142 `if let (Ok(bytes), Some(dir)) = (serde_json::to_vec(&*st), self.file.parent()) { ... let _ = write_atomic(&self.file, &bytes); }`",
  "smell","process A keeps probe X, process B keeps version Y, both started from the same file: the file ends with only one of X and Y; the lost one is recomputed (a probe or a tool run) next time")

c("RACE","state-cache","repository notes file updated",
  "crates/forge-app/src/hook/notes.rs:81",["crates/forge-app/src/hook/notes.rs:56"],
  "The notes file is per repository and shared by every session, but `record` is a read-modify-write and `take` a read then remove_file, both outside any lock (the session store lock is per session). A note recorded between take's read and its remove is lost; two sessions recording at once keep one side.",
  "notes.rs:56 `let notes = self.read(); let _ = std::fs::remove_file(&self.file);`; notes.rs:85 `let mut all = self.stored().unwrap_or_default(); ... write_json(&self.file, &all)`",
  "drift","session A's hook records a missing-tool note while `forge status` runs take(): status read the old list, then removes the file holding A's note")

c("DIFF","notes-text-output","a note's `about` after the notes file",
  "crates/forge-app/src/hook/notes.rs:70",["crates/forge-core/src/output.rs:277","crates/forge-app/src/check.rs:444"],
  "Hooks store `about` as its own field (spec 09 Notes file), but NoteStore::read cannot rebuild a NoteSubject (it has no Deserialize) and folds it into the text with subject None. Every hook note therefore reaches `forge status --json` with `about: null` and `forge check --json` with `rule: null`, against spec 11 (`about`: the rule, policy, capability, setup ... it is about).",
  "notes.rs:70 `Some(about) => Note::new(kind, format!(\"{about}: {}\", s.text))` (subject stays None)",
  "defect","a hook records {kind: missing-tool, about: python/ruff, text: \"ruff is not on this machine\"}; `forge status --json` prints {\"kind\":\"missing-tool\",\"about\":null,\"text\":\"python/ruff: ruff is not on this machine\"}")

c("DUP","report-status","a note as JSON",
  "crates/forge-app/src/check.rs:444",["crates/forge-core/src/output.rs:273"],
  "`forge check --json` builds each note's object by hand (`kind`, `rule`, `text`, `next`) while every other JSON output serialises Note (`kind`, `about`, `text`, `next`). The spec asks for the renamed key (11 line 308), but the shape is produced by two serialisers that must be kept in step by hand.",
  "check.rs:444 `json!({\"kind\": n.kind, \"rule\": n.subject.as_ref().map(|s| s.as_str()), \"text\": n.text})`",
  "smell")

c("DR9","state-cache","Forge version the shared record pins",
  "crates/forge-launcher/src/pin.rs:88",["crates/forge-apply/src/record.rs:378"],
  "forge.lock has two readers: forge-apply's toml Wire and the launcher's line scanner (deliberate, documented). They accept different texts for the same TOML.",
  "pin.rs:108 `let rest = line.strip_prefix(PIN_KEY)?.trim_start().strip_prefix('=')?`",
  "drift","forge.lock starting `\"forge\" = \"1.4.0\"` (valid TOML, quoted key): forge-apply reads forge = 1.4.0, the launcher answers NoPin")

c("DR7","apply-writing","record refused or unreadable",
  "crates/forge-apply/src/record.rs:378",[],
  "Whether a record is refused (unknown field) or unreadable is decided by matching toml's error message text.",
  "record.rs:380 `if message.starts_with(\"unknown field\") { RecordError::Refused {..} } else { RecordError::Unreadable {..} }`",
  "smell","a toml release that words the error `unknown key` turns a refused record into an unreadable one")

c("DR1","packs-loading-model","related-file rules of a data",
  "crates/forge-packs/src/load/items/enforce.rs:235",["crates/forge-packs/src/load/data.rs:88"],
  "A data's `related` entries are deserialised twice at load: data.rs parses them only to report the error and throws the value away; enforce.rs parses them again and turns an error into an empty list with `.ok()`.",
  "data.rs:88 `if let Err(e) = serde_json::from_value::<Vec<RelatedRule>>(rules.clone())`; enforce.rs:235 `.and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()`",
  "smell")

c("DR1","packs-loading-model","ast-grep rule compiled",
  "crates/forge-check/src/exec/astgrep.rs:114",["crates/forge-check/src/exec/astgrep.rs:55","crates/forge-packs/src/load/mod.rs:101","crates/forge-check/src/catalogue.rs:43","crates/forge-check/src/functions/tests.rs:127"],
  "The Catalog keeps an ast-grep rule as an untyped JSON map; it is deserialised into SerializableRuleConfig at load only to check it (result dropped), then again on every run, catalogue read and test-blocks call.",
  "astgrep.rs:55 `compile(\"check\", lang, map).map(|_| ())`; astgrep.rs:114 `compile(job.rule.id.as_str(), lang, &a.rule)`",
  "smell")

c("DR1","packs-loading-model","an action's `with`",
  "crates/forge-sdk/src/action.rs:410",["crates/forge-packs/src/load/items/rule.rs:23","crates/forge-check/src/functions/locks.rs:56"],
  "A rule's `with` stays a raw JSON map in the Catalog and is deserialised by each engine function or extension on every call; nothing checks its shape at load, so a wrong `with` shows only at run as a forge-failure note.",
  "rule.rs:23 `Action::Function { function, with: f.with.clone().unwrap_or_default() }`; locks.rs:56 `let with: SyncWith = match request.with() { ... Err(e) => return failed(..) }`",
  "smell","python/uv/lock-sync with `with: {tol: uv}`: `pack validate` passes; every check run reports a forge-failure")

c("ERR","packs-loading-model","kind schema validator",
  "crates/forge-packs/src/wire/mod.rs:320",["crates/forge-packs/src/load/data.rs:97"],
  "A kind's (or a data consumer's) JSON schema that does not compile silently turns validation off (`validator_for(..).ok()`), and the file goes straight to serde.",
  "wire/mod.rs:320 `.or_insert_with(|| jsonschema::validator_for(&kind.schema()).ok()).as_ref()`; data.rs:97 `let Some(validator) = schema.and_then(|s| jsonschema::validator_for(&s).ok()) else { return };`",
  "smell")

c("INV1","packs-loading-model","Catalog types deserialised straight from pack YAML",
  "crates/forge-packs/src/wire/tool.rs:9",["crates/forge-packs/src/wire/rule.rs:10","crates/forge-packs/src/wire/policy.rs:9","crates/forge-packs/src/wire/setup.rs:8","crates/forge-packs/src/wire/ecosystem.rs:5","crates/forge-packs/src/wire/condition.rs:9","crates/forge-packs/src/wire/mod.rs:146"],
  "About 40 model (Catalog) types derive Deserialize and are fields of the wire structs (tool_config::Config, tool_reader::Reader, tool_serve::Serve, guard::Behaviour, keys::KeysFile, command::Command...): the domain type is its own wire format, so parse-once-at-load (DR1) and 'wire never leaves' (INV1) hold only by name.",
  "wire/tool.rs:151 `pub(crate) config: Option<crate::model::tool_config::Config>`; wire/mod.rs:146 `Kind::Command => of::<crate::model::command::Command>()`",
  "drift")

c("DUP","guard-commands","shell quoting of a word",
  "crates/forge-core/src/shell.rs:4",["crates/forge-app/src/servers.rs:441","crates/forge-app/src/activate.rs:171","crates/forge-app/src/host/hooks.rs:130"],
  "forge_core::shell::quote is the owner; servers.rs has its own shell_word with another safe set (no `%`), activate.rs always single-quotes, and hooks.rs escapes a JSON text for `printf` inside `sh -c '...'` by two replaces.",
  "shell.rs:5 `\"@%+=:,./_-\".contains(c)`; servers.rs:443 `matches!(c, '-' | '_' | '.' | '/' | '=' | ':' | ',' | '+' | '@')`; activate.rs:172 `format!(\"'{}'\", path.to_string_lossy().replace('\\'', r\"'\\''\"))`",
  "drift","word `50%`: core gives `50%`, servers.rs gives `'50%'`; path `/a/b`: core gives `/a/b`, activate gives `'/a/b'`")

c("DUP","notes-text-output","JSON string literal of a text",
  "crates/forge-app/src/check.rs:427",["crates/forge-extensions/src/typescript/test_runners/edit.rs:220","crates/forge-app/src/forge_yaml.rs:39","crates/forge-app/src/servers.rs:422","crates/forge-tools/src/config/dialect.rs:333","crates/forge-apply/src/desired/commit.rs:44"],
  "Six local helpers write a text as a JSON (also YAML double-quoted) string literal with `serde_json::to_string(..)` and a private fallback (empty text, `\"\"`, `null`, `None`).",
  "check.rs:428 `serde_json::to_string(s).unwrap_or_default()`; servers.rs:422 `serde_json::to_string(name).unwrap_or_else(|_| \"\\\"\\\"\".to_owned())`",
  "smell")

c("DUP","documents-config","top-level key written into a YAML text in place",
  "crates/forge-tools/src/config/dialect.rs:439",["crates/forge-services/src/mcp/mod.rs:142","crates/forge-app/src/forge_yaml.rs:54","crates/forge-apply/src/desired/commit.rs:40"],
  "Four hand-written YAML text editors, each with its own rule for finding a top-level key and its block (starts_with(\"key:\"), indented continuation lines, flow-style refusal) and writing values as JSON; forge-core's yaml module offers only reading (parse_strict, top_list_items).",
  "mcp/mod.rs:170 `skipping = line.starts_with(key_line) || (skipping && (line.starts_with([' ', '\\t']) || line.is_empty()))`; forge_yaml.rs:61 `all.iter().position(|l| l.starts_with(&head))`",
  "smell","forge.yaml whose decisions block holds a column-0 comment line in the middle: forge_yaml.rs and mcp/mod.rs end the block at different lines")

c("DUP","documents-config","JSON document edited in place",
  "crates/forge-core/src/json_edit.rs:73",["crates/forge-extensions/src/typescript/test_runners/edit.rs:140"],
  "forge-core's JsonDoc edits JSON(C) at the spans of a positional parse; the test-runner extension edits a runner's JSON config with regexes over the text (json_insert/single_end) and strict serde_json checks, so a config with a comment cannot be edited.",
  "edit.rs:141 `let before: Value = serde_json::from_str(text).ok()?;`; edit.rs:201 `single_end(&format!(r#\"{}\\s*:\\s*\\[\"#, regex::escape(&quoted(key))), &out)?`",
  "drift","a runner config `{ // vitest\\n \"setupFiles\": [] }`: the extension gives no edit; JsonDoc::append would add the item")

c("DUP","notes-text-output","path of a file URL",
  "crates/forge-core/src/file_uri.rs:19",["crates/forge-ecosystems/src/python/modules.rs:53"],
  "modules.rs decodes a direct_url.json `file://` URL with its own `%XX` unescape into a lossy String, instead of forge_core::file_uri::path_of (raw bytes into an OsString).",
  "modules.rs:53 `.strip_prefix(\"file://\").map(unescape)`; modules.rs:81 `String::from_utf8_lossy(&out).into_owned()`",
  "drift","`file:///src/caf%E9` (Latin-1 byte): core gives the path with byte 0xE9; modules.rs gives `/src/caf\\u{FFFD}`, a folder that does not exist")

c("DUP","ecosystems","PEP 503 name normalisation",
  "crates/forge-ecosystems/src/python/mod.rs:48",["crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:22"],
  "The same normalisation (lower case, runs of -_. to one -) is written twice in two pack-code crates.",
  "mod.rs:49 `Regex::new(r\"[-_.]+\")...replace_all(&name.to_lowercase(), \"-\")`; pypi.rs:23 `regex!(r\"[-_.]+\").replace_all(n, \"-\").to_lowercase()`",
  "drift")

c("DUP","ecosystems","dependencies a package.json declares",
  "packs/typescript/ecosystem.yaml:33",["crates/forge-extensions/src/supply_chain/new_deps/npm.rs:12","crates/forge-ecosystems/src/typescript/mod.rs:202","crates/forge-extensions/src/supply_chain/new_deps/pypi.rs:10"],
  "The ecosystem data's dependency reader (dependencies, devDependencies, optionalDependencies, peerDependencies) is repeated as Rust constants: new_deps reads package.json and pyproject.toml manifests itself (NPM_SECTIONS, REQUIREMENT_KEYS, CONSTRAINT_KEYS) and package_json_deps lists the four tables again.",
  "npm.rs:12 `const NPM_SECTIONS: &[&str] = &[\"dependencies\", \"devDependencies\", \"optionalDependencies\", \"peerDependencies\"];`",
  "drift")

c("INV5","ecosystems","Docker CLI's current context",
  "crates/forge-ecosystems/src/docker/socket.rs:48",["crates/forge-ecosystems/src/docker/socket.rs:56"],
  "Pack code reads `~/.docker/config.json` and `contexts/meta/*/meta.json` with std::fs directly instead of through forge-sdk's ports (INV5, DR6).",
  "socket.rs:48 `serde_json::from_str(&std::fs::read_to_string(dir.join(\"config.json\")).ok()?).ok()?`",
  "smell")

c("DUP","servers","textDocument/diagnostic request for one file",
  "crates/forge-sdk/src/lsp.rs:207",["crates/forge-ecosystems/src/lsp.rs:83"],
  "The pull-diagnostics request of one file is built twice, once in the SDK's Lsp and once in the ecosystems wrapper around that same Lsp.",
  "both: `\"textDocument/diagnostic\", json!({\"textDocument\": {\"uri\": uri(f)}})`",
  "smell")

c("DUP","hooks-session","Claude Code systemMessage output",
  "crates/forge-app/src/host/wire.rs:286",["crates/forge-app/src/host/hooks.rs:129"],
  "The SessionStart `systemMessage` JSON is produced by render (Response::Start) and again inside the hook wrapper's shell text for the not-installed case.",
  "hooks.rs:129 `json!({ \"systemMessage\": message }).to_string()`",
  "smell")

c("SMELL","tool-run","identity of what a whole tool run would run",
  "crates/forge-check/src/run/steps.rs:265",[],
  "The key that decides two units run a tool alike is a string of Rust Debug output (`{config:?}`, `{args:?}`, `{with:?}`) joined with JSON; Debug is no stable format.",
  "steps.rs:265 `Some(format!(\"{}\\0{config:?}\", serde_json::to_string(&resolved).ok()?))`",
  "smell")

c("SMELL","report-status","whether a report section is empty",
  "crates/forge-app/src/report/mod.rs:409",[],
  "`Report::about` serialises each filtered section to JSON and inspects its arrays to decide it is empty, instead of asking the typed section.",
  "report/mod.rs:409 `let json = serde_json::to_value(&s).unwrap_or_default();`",
  "smell")

for x in C:
    if x["code"]=="SMELL": x["code"]="DR2"
    if x["code"]=="DIFF": x["code"]="GAP"
out={"modality":"boundaries","candidates":C}
json.dump(out,open("/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/sweep-r1-1.json","w"),indent=1)
print(len(C))
