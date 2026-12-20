import json
V=[]
def v(claim,verdict,evidence,why): V.append(dict(claim=claim,verdict=verdict,evidence=evidence,why=why))
C='confirmed';R='refuted';U='unsure'
# multi concepts
v("M0 starting the type service under its lifecycle: hook start() copies Starter::ensure/spawn (6 differences)",C,
 "crates/forge-app/src/hook/runtime/types.rs:93 `if world.env.servers() == Switch::Off || service.client.register(session).is_ok() { return None; }`; :97 `StartLock::take(&service.place.lock, until, &HOOK_WAITS).ok()`; :99 `Invocation::new(live.planning.ctx.exe).args(ServerName::Types.serve_args())`; start.rs:127 `load_record`, :147 `save_record`, :170 `h.fingerprint == *fingerprint`",
 "Same question (make the repo's type service answer, spawning `forge serve types` under the start lock). All six differences hold: the hook never loads/saves the record, accepts any fingerprint via register(), drops the lock error with .ok(), and words its own failure note. Extra consequence: since (_, Answering) -> Ready in lifecycle.rs:139, a service the hook starts later turns a GaveUp/Failed record back to Ready at the next ensure, so the hook bypasses the restart limit. Missed implementation: crates/forge-services/src/serve.rs:102-105 re-does client::ensure (Starter::ensure + TypesClient::new + load mapped to Unavailable) for `forge serve lsp`.")
v("M1 whether servers are switched off: FORGE_SERVERS=off persisted as Disabled by Starter::ensure (defect)",C,
 "start.rs:129-132 `if self.servers == Switch::Off { sup.step(Event::SwitchedOff, ..); save_record(place, &sup)?; return Err(ServiceError::Disabled); }`; lifecycle.rs:137-138 `(State::Disabled, Event::StartRequested) => Refuse(Disabled)`, `(State::Disabled, _) => (State::Disabled, ..)` placed BEFORE `(_, Event::Answering(..))`; start.rs:209-211 status returns `other => other` from the record",
 "Input FORGE_SERVERS=off forge check, then forge check with servers on: load_record gives Disabled; whether or not a service answers, the Disabled arms win (even Answering cannot leave Disabled), ensure returns Err(Disabled) which servers.rs:127 swallows silently; forge status reports 'disabled'. Four readers of Env::servers confirmed (start.rs:129, :198, serve.rs:90, hook types.rs:93). Also: step() returns Effect::Stop for a Ready record but ensure calls step, not drive, so that effect is silently dropped.")
v("M2 error of a server that is not running: starter, proxy::ended, Service::supervise/server/Slot::failure each map State/Refusal to an error",C,
 "error.rs:87 `ServiceError::refused`; start.rs:149-158 State match; proxy.rs:103-108 `other => ServiceError::Failed { label, why: other.to_string() }`; types/service/mod.rs:235 `Refusal::Disabled => \"servers are switched off\".to_owned()`; error.rs:13 `servers are switched off (FORGE_SERVERS=off)`",
 "Copies confirmed. Correction to the stated text: proxy::ended for Absent/Starting renders through ServiceError::Failed's format, i.e. '<label> did not start: starting' (error.rs:24), not 'the X MCP server failed: starting'. The not-ready text is duplicated (start.rs:190 'not ready within {} s; see {}' vs error.rs:46 '{label} was not ready within {secs} s; see {log}').")
v("M3 health of a server on its socket: control::ping/Health/Answer vs TypesClient::ping/Status",C,
 "control.rs:25-33 Health{pid,fingerprint,notes}; types/mod.rs:126-149 Status{pid,..,fingerprint,..,notes}; connections.rs:91-96 `None => (self.fingerprint.clone(), ..)`, `Some(u) => .. get(u).cloned().unwrap_or_default()`; running.rs:44 `if status.fingerprint == Fingerprint::default()`",
 "Same op on the same socket answered by Shared::status; unaddressed ping (control) yields the service fingerprint, addressed ping a unit's or the default for an unprepared unit. Difference as stated.")
v("M4 stopping the server on a socket: control::stop vs TypesClient::stop",C,
 "control.rs:54-57 `let _: serde_json::Value = crate::socket::call(addr, &Control::Stop, wait)?; wait_gone(..)`; client.rs:218-221 `self.checked(&Request::Stop)?; crate::control::wait_gone(..)`; connections.rs:252 stopped() -> Failure::Stopping",
 "TypesClient::stop goes through failure(): a Stopping answer becomes Err(TypesError::Stopping) before wait_gone; control::stop ignores the body. Difference holds.")
v("M5 one JSON-line call on a socket: opened/call vs call_while vs client::relay",C,
 "socket.rs:117-136 call_while and :145-163 opened are line-for-line the same connect/timeout/write/read; client.rs:280-286 `UnixStream::connect(..)`, `from_service.read_line(&mut line)` with no set_read_timeout; socket.rs:158 `drop(reader)`; forge-tests/src/serve.rs:77 `set_read_timeout(Some(Duration::from_secs(START_SECS)))`",
 "All four differences hold: relay can block forever (a hung host never answers), call_while loops on more(), opened drops its BufReader, the harness uses the 60 s start wait per answer.")
v("M6 writing one JSON line: rpc::write_line copied in call_while, opened, serve_lines, proxy::send, Input::send",C,
 "rpc.rs:63-68; socket.rs:120-123 `line.push(b'\\n')`; socket.rs:148-151; socket.rs:194; proxy.rs:98-100 `let _ = w.write_all(..)...`; child.rs:78 `writeln!(w, \"{body}\")`",
 "Same bytes; proxy::send discards errors.")
v("M7 Content-Length framed message written: write_frame vs Input::send Frame arm vs harness Lsp::send",C,
 "rpc.rs:57 `write!(w, \"Content-Length: {}\\r\\n\\r\\n\", body.len())`; child.rs:77 `write!(w, \"Content-Length: {}\\r\\n\\r\\n{body}\", body.len())`; forge-tests/src/lsp.rs:67",
 "Identical bytes, three writers.")
v("M8 Content-Length framed message read: product read_body vs harness read (3 differences)",C,
 "rpc.rs:37-41 `k.eq_ignore_ascii_case(\"content-length\")`, `len = v.trim().parse().ok()`; rpc.rs:51 `unwrap_or(Value::Null)`; forge-tests/src/lsp.rs:55-61 `line.strip_prefix(\"Content-Length:\")`, `len = v.trim().parse().ok()?`, `serde_json::from_slice(&body).ok()`",
 "Lower-case header: harness len stays 0, empty body fails JSON, read returns None and the reader thread ends. Non-JSON: product null, harness ends. Small correction: on an unparsable length the harness returns None at that header line (`.ok()?`), it does not 'stop at the blank line'; the product skips to the next header block.")
v("M9 serving JSON-line requests on a connection: connections::serve vs dead socket::serve_lines",C,
 "socket.rs:168 `pub fn serve_lines` (no caller in the workspace); connections.rs:145-180 serve",
 "grep finds no caller of serve_lines; serve adds the relay switch and the held-session unregister.")
v("M10 LSP position and its byte offset: ecosystems Pos/index_of, sdk edited offset, docs::offset",C,
 "ecosystems/lsp.rs:185-189 Pos::from_json `v.get(\"line\")?`; sdk/lsp.rs:254 `p[\"line\"].as_u64()?` inside `.collect::<Option<_>>()?`; docs.rs:84-85 `.unwrap_or(0)`; docs.rs:89 utf8 branch; sdk/lsp.rs:44 `\"positionEncodings\": [\"utf-16\"]`",
 "Missing line/character: 0 in docs, whole edit list None in edited(), location skipped in ecosystems. Clamping: index_of returns text.len() past the last line and stops at '\\n'; docs returns end; edited returns text.len() / line end: agree. UTF-8 branch reachable only if a server ignores the offered encodings.")
v("M11 JSON value as a list: sdk lsp::list vs ecosystems as_array",C,
 "sdk/lsp.rs:355-362 and ecosystems/lsp.rs:306-313: same doc comment and same three-arm match",
 "Byte-identical copy.")
v("M12 diagnostic of an LSP diagnostic: ecosystems lsp::diagnostic, tsserver diagnostics, served.rs output/level",C,
 "ecosystems/lsp.rs:328 `.split('\\n').collect::<Vec<_>>().join(\" \")`; served.rs:194 `.lines().next().unwrap_or_default()`; ecosystems/lsp.rs:320 `Some(3 | 4) => DiagSeverity::Info`; served.rs:273-274 `levels.get(&severity).or_else(|| served.levels.get(\"*\"))`",
 "Message 'Type X\\nis not assignable' -> 'Type X is not assignable' vs 'Type X'. Severity mapping differs as stated; position +1 and string/number code read alike.")
v("M13 which diagnostic severities count: ecosystems filter <=2 before diag::counts",C,
 "ecosystems/lsp.rs:134 `.filter(|d| d[\"severity\"].as_u64().is_none_or(|s| s <= 2))`; diag.rs:8-14 counts with `DiagSeverity::Info => false`; tsserver.rs:160 `Some(\"suggestion\" | \"message\") => continue`",
 "Info never reaches counts from either protocol; two filters decide.")
v("M14 pull diagnostics request of a file: sdk Lsp::asked vs ecosystems Lsp::report",C,
 "sdk/lsp.rs:207 and ecosystems/lsp.rs:83 both `\"textDocument/diagnostic\", json!({\"textDocument\": {\"uri\": uri(f)}})`",
 "Identical request built twice over the same connection.")
v("M15 name and version of a server, and its did-not-start failure: sdk describe/start vs TsServer::start",C,
 "sdk/lsp.rs:52 `format!(\"{name} did not start: {e}\")`, :82 `self.name.split(' ').next()`; tsserver.rs:67-68 `server.name.split(' ').next()`, same did_not_start closure",
 "Same first-word rule and failure text written twice.")
v("M16 what a server is told when a file changed on disk: sdk Lsp::changed vs TypeService::changed",C,
 "sdk/lsp.rs:309-316 `(true, false) => self.close(path)`; type_server.rs:296-303 `if self.server.is_open(file) { if file.exists() { let _ = self.sync(file); } return; }`",
 "Shown-then-deleted file: SDK sends didClose; ecosystems sends nothing and keeps texts/versions. Defect as stated.")
v("M17 what a server was shown: TypeService.texts vs sdk Lsp.versions vs TsServer.shown",C,
 "type_server.rs:94-100 sync compares `self.texts.get(file) != Some(&text)`; python/types.rs:225 `s.server.show(path, &shown.text)` (also :95,:177,:183,:194,:257,:325) bypass texts; python/types.rs:150 `ask_types(s, path, &shown, &active)?` returns early on error",
 "After a failed question (any `?` between an overlay show and the restoring show at :183/:194), texts still holds the disk text, so the next sync does not re-show and the server keeps the overlay. Same hole in type_server.rs:359 diagnose (base shown via server.show, then `?`).")
v("M18 served diagnostics of a type service's server: Lsp::served vs TypeService::served",C,
 "sdk/lsp.rs:327-330 and type_server.rs:370-373 both `absolute(root, asked)` then `asked.ask.unwrap_or(ServedAsk::WorkspaceDiagnostic)`; served.rs:76 `Asked { ask: Some(served.ask), .. }`",
 "Identical bodies; None default decided twice though the only producer sets Some.")
v("M19 whether an operation is answered by its server: served.is_some() inline",C,
 "items.rs:485-488 `o.served.is_some()`; base.rs:197 `d.served.is_some()`; served.rs:27 `bound.decl().served.as_ref()?`; judge.rs:226-229 `rule.enforce.iter().any(|e| e.served_tools(catalog).next().is_some())`",
 "Predicate rewritten inline. judge counts every enforcement, plan type_tools only those in_effect (plan.rs:242) - difference holds.")
v("M20 whether a path is a type server's watched file: empty watch any vs none",C,
 "types/service/mod.rs:413 `watch.is_empty() || ..`; base.rs:201-203 `types.watch.iter().any(|w| w == e)`; served.rs:51-52 same; tool_serve.rs:195 doc 'empty: any'; served.rs:60 `if !watched(file) { return None; }`",
 "watch: [] -> service re-sends all, base.rs shown() returns true (nothing watched changed), served.rs drops every overlay and an stdin op returns None. Defect as stated.")
v("M21 whether a rule needs the type service, and which tools' servers: plan vs hook asked vs type_project vs judge",C,
 "project.rs:130 `rule.enforce.iter().any(|e| e.asks_types(true))` then only `language.types` tool; hook types.rs:179-184 `u.scope.language()?.types` + `e.enforcement.tools().contains(&tool)` + `service_language`; plan.rs:244 `out.dedup()`; servers.rs:166 `if !tools.iter().any(|t| t.id == tool.id)`",
 "All three differences hold; dedup is adjacent-only but the consumer de-duplicates again.")
v("M22 type service slot of a tool's server: server_slot vs config.rs fallback vs hook service_language",C,
 "support.rs:474-477 `Some(if self.type_service.is_some() { types.language.clone() } else { self.id.to_string() })`; config.rs:262 `tool.server_slot().unwrap_or_else(|| types.language.clone())`; hook types.rs:131-132 serve.types.language; host.rs:243-245 UnknownLanguage; client.rs:53 UnknownLanguage -> ForgeFailure; hook types.rs:225 `Err(e) => answer.notes.push(e.note())`",
 "Fallback unreachable (server_slot is Some whenever types is). A language whose types tool has no type_service code: slot = tool id, hook asks Diagnostics with language name -> 'the type service has no X language' -> forge-failure note after every edit. Mechanism confirmed; whether a bundled pack declares such a language was not checked.")
v("M23 failure of a request for a slot no server serves: Host::route vs Service on_job/not_by/unavailable/server",C,
 "host.rs:240-246 Served -> Failed 'has no {slot} server', else UnknownLanguage 'has no {slot} language'; host.rs:185 and mod.rs:135 both `format!(\"no server serves {language} here\")`; mod.rs:388-394 unavailable by config membership; mod.rs:381 not_by 'has no {slot} server'; mod.rs:194 'has no {lang} language'",
 "Decided in host and again in the instance. Also mod.rs:355-356 computes not_by twice and unwrap_or_default()s an Option it just matched Some.")
v("M24 what a changed file does to the type service's servers: Service::changed environment branch unreachable",C,
 "config.rs:293 `environment: Globs::default()` in TypesConfig::instance; mod.rs:399 `if paths.iter().any(|p| self.config.environment.is_match(p))`; host.rs:390-404 Host::changed sends Job::Reset",
 "Instances only receive instance() configs, so the branch is dead; Host decides the reset.")
v("M25 JSON-RPC message envelope: JsonRpc vs relay.rs inline json!",C,
 "relay.rs:48 `json!({\"jsonrpc\": \"2.0\", \"method\": ..})`, :84, :112, :140 `json!({\"jsonrpc\": \"2.0\", \"id\": id, \"result\": ..})`; types.rs:498 JsonRpc::error; types.rs:503-507 Wire::message; forge-tests/src/lsp.rs:72",
 "Envelope spelled in five places.")
v("M26 kind of a JSON-RPC message: JsonRpc::incoming vs proxy answer_id/client_line vs relay vs harness",C,
 "types.rs:510 `msg.get(\"id\").filter(|i| !i.is_null())`; proxy.rs:127 `msg.get(\"method\").is_none().then(|| msg.get(\"id\").cloned()).flatten()`; relay.rs:81 `match (method.as_str(), msg.get(\"id\").cloned())` with arm `(_, Some(id))`; forge-tests/src/lsp.rs:88-93",
 "id:null error line -> proxy Some(Null) (also triggers ReadyCheckPassed at proxy.rs:238); incoming -> Other. Relay: any message with id:null (even didOpen, since its arm requires None) becomes a request answered with id null. Harness drops server-to-client requests.")
v("M27 whether a major version is in a range: Majors::holds vs PackageVersion::holds",C,
 "tool_serve.rs:39-40 `self.min.is_none_or(|m| major >= m) && self.max.is_none_or(|m| major <= m)`; tool_serve.rs:253-255 identical",
 "Same min..=max test and same fields twice.")
v("M28 type service client of a unit: Place::of + TypesClient::new at each site",C,
 "running.rs:29-31; hook types.rs:44-45 `.ok()?`; app types.rs:17-19 AppError::Other; judge.rs:90 `.ok()?.socket`; servers.rs:117; machine.rs:192",
 "Five assemblies, errors differ as stated.")
v("M29 waits capped by a deadline",C,
 "running.rs:62-64 `waits.question = waits.question.min(within); waits.ping = waits.ping.min(within);`; forge-check/src/types.rs:36-38 identical with `left`",
 "Identical.")
v("M30 timeout while a language loads: loading_aware vs types() inline",C,
 "client.rs:187 `Err(TypesError::Timeout) if self.ping().is_ok_and(|s| s.loading.iter().any(|l| l == lang)) => Err(TypesError::Loading)`; client.rs:226-228 same rule",
 "Same rule written twice.")
v("M31 MCP server section of a tool: mcp_of inline copies",C,
 "mcp/mod.rs:65-67; servers.rs:265 `tool.serve.as_ref()?.mcp.as_ref()?`; hook/cache.rs:267 `t.serve.as_ref()?.mcp.as_ref()?`; machine.rs:183 `tool.serve.as_ref().and_then(|s| s.mcp.as_ref())`",
 "Identical accessor.")
v("M32 MCP servers set up in a project: mcp_holding vs session plan vs status vs relayed",C,
 "servers.rs:258-269 active pack + holding; hook/cache.rs:265-268 every catalog tool; machine.rs:179-185 tools in the resolved table; servers.rs:198 `catalog.tools().filter_map(mcp::mcp_of)` (every tool)",
 "Four different selections of the same set; difference as stated.")
v("M33 how notes name a server",C,
 "client.rs:252-254 'the type service'; hook types.rs:124-128 capitalised; machine.rs:187 `format!(\"the {m} MCP server\")`; mcp/mod.rs:89 `mcp.label.clone()`; lifecycle.rs:234 Supervisor::label (no caller)",
 "Status names the MCP server differently from its supervisor/notes.")
v("M34 MCP server's start arguments ({project} expansion): prepare vs mcp_entry",C,
 "mcp/mod.rs:96-104 fills {root} and expands PROJECT to start.project; servers.rs:408 `if a == \"{project}\" { from_cwd }` and no fill of other args",
 "All three differences hold ('{root}' stays literal in the .mcp.json fallback).")
v("M35 placeholder values of a pinned package: package_vars vs mcp_entry vars",C,
 "provision.rs:715 `(\"name\", pin.tool.as_str())`; servers.rs:404 `(\"tool\", tool.to_string())`; servers.rs:393 `PinSource::Release(_) => (tool.to_string(), ..)`",
 "{name} vs {tool} confirmed; package_vars is only built for package pins (it takes &Package), so the release difference is a scope difference rather than a conflicting answer.")
v("M36 template with named values filled: template::fill vs replace-fold, project_files, lone placeholder copies",C,
 "servers.rs:405 `vars.iter().fold(w.to_owned(), |t, (k, v)| t.replace(..))`; template.rs:4 'a value is never read for placeholders again'; servers.rs:426-435 per-line {languages} and `text.replace(\"{name}\", ..)`; config.rs:229-231 lone_placeholder; served.rs:250 same strip_prefix/strip_suffix",
 "Fold re-fills values (runtime value containing '{package}' is filled again by the next fold step). Extra difference: lone_placeholder accepts names with whitespace ('{a b}') which template::parts treats as literal text.")
v("M37 shell quoting of a word: shell::quote vs shell_word vs exec/activate",C,
 "shell.rs:5 safe set `\"@%+=:,./_-\"`; servers.rs:443-444 set without '%'; exec.rs:93 and activate.rs:171 always quote",
 "'50%' bare in quote, quoted in shell_word.")
v("M38 forge serve words of a server",C,
 "server.rs:43-50 serve_args (Types, Mcp); serve.rs:41-48 parse; mcp/mod.rs:122 `vec![forge, \"serve\", \"lsp\", id]`; servers.rs:413 `exec claude-forge serve mcp {server}`",
 "Words built in three places plus a parser. Additional: the ServerName::Mcp arm of serve_args is dead (no Starter ever ensures an MCP ServerName; ServerName::Mcp is built only in machine.rs:187 for status).")
v("M39 hash of bytes as hex: Fingerprint::of and socket::address hand-roll sha256+hex",C,
 "server.rs:105-109 `Sha256::new(); h.update(FORGE_VERSION..); h.update(b\"\\n\"); ..; hex(&h.finalize())`; socket.rs:26-27 `Sha256::digest(..)`, `hex(&digest[..8])`; hash.rs:47 of_bytes",
 "Fingerprint::of and address are copies. The sdk lsp.rs:288 DefaultHasher entry answers a different question (an in-process change marker, not a stable hex digest); counting it as a copy is doubtful.")
v("M39 implementation sdk/lsp.rs:288 hash listed as copy of 'hash of bytes as hex'",R,
 "sdk/lsp.rs:288-293 `DefaultHasher::new(); text.hash(&mut h); h.finish()` used only at :106 and :134 to compare texts in memory",
 "Different question: whether a document's text changed within one process, returns u64, never hex nor persisted.")
v("M40 path of a file uri: path_of vs modules.rs unescape",C,
 "file_uri.rs:21 `percent_decode_str(rest)`; modules.rs:66-68 `u8::from_str_radix(h, 16)` (accepts a leading '+'), :80 `String::from_utf8_lossy(&out)`",
 "'%FF' -> byte 0xFF vs U+FFFD; '%+1' decoded by unescape only.")
v("M41 place of a server on disk: Place::of joins lock/record beside Home; harness re-derives socket",C,
 "server.rs:90-91 `state.join(format!(\"{stem}.starting\"))`, `state.join(format!(\"{stem}.supervision.json\"))`; forge-tests/src/state.rs:88-94 any `^forge-[0-9a-f]{16}\\.sock$` in tmp; s06_tools/servers.rs:145 `n.starts_with(\"forge-\")`",
 "Confirmed as stated.")
v("M42 socket address of a server",C,
 "socket.rs:19 `SUN_PATH_MAX: usize = 103`; s06_tools/servers.rs:123 `<= 103`; :134 regex",
 "Harness re-types the limit and the name pattern.")
v("M43 start lock of a server: release::lock_file vs StartLock::take",C,
 "release.rs:41-45 create_dir_all + `OpenOptions::new().create(true).truncate(false).write(true)`; lock.rs:20-28 same",
 "StartLock re-implements the opening. The launcher entry (download.rs:87-90) calls release::lock_file: it is a delegate, not a copy.")
v("M43 implementation forge-launcher/src/download.rs:87 listed as copy",R,
 "download.rs:90 `let lock = release::lock_file(&lock_path).map_err(..)?;`",
 "Calls the owner; kind is delegate.")
v("M44 polling until a deadline: six loops with Instant::now/sleep",C,
 "child.rs:153-159; control.rs:62-65; lock.rs:29-37; start.rs:164,179-187; hook types.rs:96,104-109; judge.rs:95-100 `Duration::from_millis(500)`; connections.rs:259 `Duration::from_millis(200)`",
 "All present; Starter holds &Clock (start.rs:29) yet uses Instant::now.")
v("M45 text of a file a server is shown: lossy vs strict reads",C,
 "sdk/lsp.rs:132-133 lossy; sdk/lsp.rs:238 `std::fs::read_to_string(f)`; ecosystems/lsp.rs:254-256 lossy; base.rs:213 `std::fs::read_to_string(change.base_copy(path)?).ok()?`; change.rs:147-148 lossy",
 "Invalid UTF-8 byte: diagnostics lossy, formatting io error, base overlay entry silently dropped.")
v("M46 lexical normal form of a path: normalize_lexically vs served.rs normal",C,
 "served.rs:143-145 `ParentDir => { out.pop(); }`; relpath.rs:56-62 keeps a leading '..'",
 "'../a' -> 'a' vs '../a'. In served.rs the input is cwd.join(f) (absolute) so the leading-'..' case needs a relative cwd, but the answers differ.")
v("M47 identifier character of a type-service language: ASCII helpers vs Unicode last_name",C,
 "ecosystems/lsp.rs:259-266 `b.is_ascii_alphabetic()`; python/types.rs:441-443 `f.is_alphabetic()`; python/types.rs:459-465 word_at via next_word",
 "'class Café' -> word_at 'Caf'; last_name accepts 'café.x'.")
v("M48 fresh binding name of a range",C,
 "python/types.rs:429 `format!(\"(__forge_t{n} := (\")`; python/types.rs:228 `open + 3`; typescript/types.rs:232-238 (per ledger)",
 "Format and hand-coupled offsets confirmed in Python; TS lines not re-read.")
v("M49 byte offsets of the syntax errors of a shown text",C,
 "python/types.rs:232 `syntax()?.into_iter().map(|p| index_of(&shown.text, p)).collect()`; :261 same; :326 same",
 "Identical map repeated.")
v("M50 server failure of an unreadable file: failed() vs TS check inline",U,
 "type_server.rs:95 `read_text(file).ok_or_else(|| failed(format!(\"cannot read {}\", ..)))`",
 "Owner seen; typescript/types.rs:165-173 not re-read in detail (ledger F49 quotes the inline copy).")
v("M51 declarations of a type and its supertypes: walk and 64 limit twice",C,
 "python/types.rs:413 `todo.pop().filter(|_| seen.len() < 64)`",
 "Python side confirmed; TS walk per ledger.")
v("M52 starting a supervised child for a server: Child::start vs Connection::start vs Proxy::spawn",C,
 "rpc.rs:105-107 `launch.command.split_first()`, `Invocation::new(program).args(args).cwd(..)`; proxy.rs:56-63 same split, `let _ = std::fs::create_dir_all(dir);`",
 "Same argv->Invocation build twice; proxy ignores the home creation error.")
v("M53 how tools are found for a server: Resolution vs LaunchContext",C,
 "launch.rs:15-28 Resolution fields; launch.rs:47-55 rebuilds LaunchContext field for field with package_dir from Package",
 "Mirror type.")
v("M54 first file matching a one-segment glob path: first_match vs way_read vs identities",C,
 "tools/serve.rs:67-84 `Dialect { hidden: Hidden::Matched }`, sorted read_dir; environments.rs:221-232 same with Hidden::Matched; tools/launch.rs:141-145 `Dialect::FILES`, sorted read_dir",
 "The shared step is 'entries of a directory matching a one-name glob, in name order' (the three then take first / all / ids). Hidden-file difference holds. Concept name should be the shared step.")
v("M55 installed version of a package from its manifest: coerce vs parse",C,
 "servers.rs:372 `.and_then(|v| Version::coerce(&v))`; wiring.rs:122 `return Version::parse(&v).ok();`; version.rs:27-28 parse = nodejs_semver strict",
 "'0.6.0.post1' -> 0.6.0 vs None. Whether nodejs_semver rejects '2.0' was not verified.")
v("M56 environment files of a unit as globs: format! prefix vs relpath::join",C,
 "servers.rs:320 `format!(\"{unit}/{}\", p.glob)`; relpath.rs:84-86 join drops '.'; servers.rs:325 `Globs::new(..).unwrap_or_default()`",
 "'./pyproject.toml' in 'a' -> 'a/./pyproject.toml'; one invalid glob drops all.")
v("M57 kind of a server's tool (read, edit, refused): hook Server vs apply ServerTools",C,
 "hook/cache.rs:73-88 Server{read,edit,refused,paths}; cache.rs:318-321 server_of; servers.rs:296-300 ServerTools{server,read,edit}; cache.rs:265-268 every catalog tool vs servers.rs:290 mcp_holding",
 "Two projections of serve.mcp.tools; refused only in hooks.")
v("M58 MCP tool name of a server tool: host vs forge-apply 'mcp__{name}' vs guard permission",C,
 "desired/mod.rs:334 `format!(\"mcp__{name}\")`; host/hooks.rs:95 `format!(\"mcp__{}__{t}\", s.server)`; host/wire.rs:75 `strip_prefix(\"mcp__\")`",
 "forge-apply copy confirmed.")
v("M58 implementation crates/forge-guard/src/permission.rs:139 listed as copy of 'MCP tool name of a server tool'",R,
 "permission.rs:139 `let tool_ok = rt == tool || tool.strip_prefix(rt.as_str()).is_some_and(|r| r.starts_with(\"__\"));`",
 "Answers 'does a permission rule name cover a tool name' (Claude Code's '__' prefix rule), has no 'mcp__' literal and does not compose a server tool name; a different question (still Claude Code knowledge outside host, INV7).")
# defect / drift findings
F=lambda i,code,at: f"F{i} [{code}] {at}"
v(F(18,"defect/DR10","lifecycle.rs:137"),C,"start.rs:129-132 save_record after SwitchedOff; lifecycle.rs:137-138 Disabled arms before Answering; servers.rs:127 `Err(ServiceError::Disabled) => {}`","Disabled is persisted and never left; even an answering service cannot move the record out of Disabled. Input as stated.")
v(F(19,"defect/DR10","lifecycle.rs:140"),C,"lifecycle.rs:140-144 GaveUp arms; start.rs:139-141 StartRequested when ping fails; spec/06-tools.md:676 'not started again in that session'","Persisted across sessions for forge check. Nuance: the SessionStart hook ignores the record and starts the service; the next ensure then steps Answering -> Ready, so a session start clears it (by bypassing the limit), not only deleting the file.")
v(F(21,"defect/DR3","typescript/types.rs:33"),C,"typescript/types.rs:33 `if launch.server.protocol.as_deref() == Some(\"tsserver\")`; tool_serve.rs:296 `pub protocol: Option<String>`","Any other value silently means LSP; no load validation found.")
v(F(22,"drift/DR4","sdk/types.rs:345"),C,"types.rs:343-345 `pub ask: Option<ServedAsk>`; sdk/lsp.rs:329 and type_server.rs:372 unwrap_or(WorkspaceDiagnostic); served.rs:76 Some","As stated.")
v(F(33,"defect/DR9","type_server.rs:81"),C,"type_server.rs:81 texts; python/types.rs:225/257/325/95 `s.server.show(..)`; python/types.rs:150 `ask_types(..)?`","Error after an overlay show leaves the server on the overlay while texts says disk text. Confirmed.")
v(F(34,"defect/DR9","mcp/proxy.rs:217"),C,"proxy.rs:217 in-memory Supervisor, no save_record anywhere in mcp/; start.rs:201-211 status: socket None -> record; server.rs:84 MCP socket None","forge status always reports an MCP server 'absent' with no notes, even while it runs.")
v(F(35,"drift/DUP","hook/cache.rs:75"),C,"see M57","Confirmed.")
v(F(37,"drift/DUP","hook/runtime/types.rs:166"),C,"see M21","Confirmed.")
v(F(39,"defect/DUP","hook/runtime/types.rs:91"),C,"see M0","Confirmed.")
v(F(40,"drift/DUP","pack/project.rs:130"),C,"see M21","Confirmed.")
v(F(41,"drift/DUP","machine.rs:187"),C,"see M33","Confirmed.")
v(F(42,"defect/DUP","base.rs:201"),C,"see M20","Confirmed.")
v(F(43,"drift/DUP","file_uri.rs:19"),C,"see M40","Confirmed (the ledger's own difference makes it a difference, not only drift).")
v(F(44,"drift/DUP","ecosystems/lsp.rs:134"),C,"see M13","Confirmed.")
v(F(46,"drift/DUP","python/types.rs:97"),C,"python/types.rs:99-100 `format!(\"[{}] {}\", ..)`, `pattern.captures(&said)`; tool_diagnostics.rs:111-118 unresolved() applies `relative`; python/types.rs:38 `regex::Regex::new(p)`","Copy ignores `relative` and recompiles the pattern with another engine.")
v(F(47,"drift/DUP","type_server.rs:370"),C,"see M18","Confirmed.")
v(F(50,"drift/DUP","plan.rs:244"),C,"plan.rs:244 `out.dedup()`; servers.rs:166","Confirmed.")
v(F(51,"drift/DUP","load/checks.rs:257"),C,"see M19","Confirmed for base.rs and items.rs; checks.rs lines not re-read.")
v(F(53,"drift/DUP","tool_serve.rs:35"),C,"see M27","Confirmed.")
v(F(55,"drift/DUP","sdk/lsp.rs:253"),C,"see M10","Confirmed.")
v(F(56,"defect/DUP","sdk/lsp.rs:276"),C,"sdk/lsp.rs:276 `spans.sort_by(|a, b| b.0.cmp(&a.0))` (stable) then per-span replace_range","Two inserts at 0:0 ['a','b'] on 'x' -> 'bax' (LSP: 'abx'). Defect confirmed. The DUP pairing with docs.rs:65 is doubtful: didChange contentChanges are applied sequentially by LSP, TextEdits simultaneously; different questions.")
v(F(58,"defect/DUP","sdk/lsp.rs:309"),C,"see M16","Confirmed.")
v(F(59,"drift/DUP","sdk/lsp.rs:356"),C,"see M11","Confirmed.")
v(F(61,"drift/DUP","sdk/types.rs:501"),C,"see M25","Confirmed.")
v(F(63,"drift/DUP","child.rs:77"),C,"see M7","Confirmed.")
v(F(64,"drift/DUP","control.rs:44"),C,"see M3","Confirmed.")
v(F(65,"drift/DUP","control.rs:54"),C,"see M4","Confirmed.")
v(F(67,"drift/DUP","mcp/mod.rs:97"),C,"see M34","Confirmed.")
v(F(68,"drift/DUP","mcp/proxy.rs:125"),C,"see M26","Confirmed; differences make it more than drift.")
v(F(69,"drift/DUP","rpc.rs:63"),C,"see M6","Confirmed.")
v(F(72,"drift/DUP","server.rs:43"),C,"see M38","Confirmed.")
v(F(73,"drift/DUP","socket.rs:111"),C,"see M5","Confirmed.")
v(F(74,"drift/DUP","start.rs:149"),C,"see M2","Confirmed.")
v(F(75,"drift/DUP","client.rs:186"),C,"see M30","Confirmed.")
v(F(76,"drift/DUP","config.rs:262"),C,"see M22","Confirmed.")
v(F(77,"drift/DUP","diag.rs:23"),C,"diag.rs:23-37; forge-check exec/mod.rs:413-430 drop_seen `*was.entry(k).or_default() += 1` then consume; extensions python/whole.rs:47-49 base_n counting","Same one-for-one multiset difference three times.")
v(F(78,"drift/DUP","running.rs:62"),C,"see M29","Confirmed.")
v(F(79,"drift/DUP","host.rs:236"),C,"see M23","Confirmed.")
v(F(80,"drift/DUP","forge-tests/src/lsp.rs:44"),C,"see M8","Confirmed.")
v(F(81,"drift/DUP","forge-tests/src/state.rs:83"),C,"see M41","Confirmed.")
v(F(82,"defect/DUP","served.rs:186"),C,"see M12","Confirmed.")
v(F(84,"defect/ERR","hook/runtime/types.rs:67"),U,"types.rs:63-67 `if !started { return; }`; :70 `let _ = service.client.load(None);`; connections.rs:236-240 register is service-level (status(None))","Dropping load() errors silently is real (ERR). The early return is less clear as a defect: registration is unaddressed, so a failure for unit 'a' is the service not answering, which unit 'b' would hit too; the 'a fails transiently, b skipped' input is possible but marginal.")
v(F(85,"defect/ERR","base.rs:213"),C,"see M45","Confirmed.")
v(F(86,"defect/ERR","python/types.rs:38"),C,"python/types.rs:38 `regex::Regex::new(p).ok()`; tool_diagnostics.rs:113 `u.pattern.regex().captures(line).ok()??` (fallible engine with look-around)","A Pattern the regex crate cannot compile turns 06.164 off silently.")
v(F(96,"drift/INV7","desired/mod.rs:334"),C,"desired/mod.rs:334 `format!(\"mcp__{name}\")`","Claude Code naming outside host.")
v(F(101,"drift/LIT","python/types.rs:429"),C,"see M48","Confirmed.")
v(F(122,"drift/ARCHWRONG","ARCHITECTURE.md"),C,"start.rs:164 `Instant::now()`; socket.rs:59 `UnixStream::connect`; ARCHITECTURE.md layer 0 'The only crate that touches the environment, processes, HTTP or the clock'","Clock and sockets are touched in forge-services directly.")
v(F(124,"drift/DOC","s06_tools.rs:21"),C,"s06_tools.rs:21-23 lists 06.123, 06.126, 06.133, 06.137 as untested; servers.rs:37 s06_123_b, :217 s06_126_b, :579 s06_133_a, :606 s06_137","Doc contradicts tests.")
v(F(129,"drift/DUP","host/hooks.rs:95"),C,"see M58","Confirmed for apply; the guard pairing answers another question (see M58 refutation).")
v(F(131,"defect/DUP","servers.rs:388"),C,"see M35/M36","Confirmed for {name}/{tool}; release part is a scope difference.")
v(F(132,"defect/DUP","wiring.rs:122"),C,"see M55","Confirmed for '0.6.0.post1'; npm '2.0' not verified.")
v(F(133,"drift/DUP","forge-apply record.rs:289"),C,"record.rs:288-296 `in_dot_dir = rel.starts_with('.') && rel.contains('/')`; desired/mod.rs:336-338 `self.owned(ArtifactPath::base(path)?, ..)` for every serve.mcp file","No load check ties serve.mcp files to dot directories; bundled serena uses .serena/ so no current failure.")
v(F(134,"defect/DUP","relpath.rs:50"),C,"see M46","Confirmed.")
v(F(135,"drift/DUP","shell.rs:4"),C,"see M37","Confirmed; '50%' makes it a difference.")
v(F(136,"defect/DUP","ecosystems/lsp.rs:264"),C,"see M47","Confirmed.")
v(F(138,"drift/DUP","launch.rs:102"),C,"launch.rs:102-104 delegates to template::render; servers.rs:405 fold-replace","launch::fill is a delegate (fine); the servers.rs copy is the problem.")
v(F(140,"drift/DUP","lock.rs:20"),C,"see M43","Confirmed.")
v(F(141,"drift/DUP","server.rs:90"),C,"see M41","Confirmed.")
v(F(142,"drift/DUP","socket.rs:26"),C,"see M39","Confirmed.")
v(F(144,"drift/DUP","s06_tools/servers.rs:138"),C,"see M41","Confirmed.")
v(F(147,"drift/ERR","environment.rs:26"),C,"environment.rs:27 `self.format.parse(text).ok()?`","Parse failure reads as no version with no note. The 'Version: 2.1' example depends on nodejs_semver strictness (not verified).")
v(F(156,"drift/SPECCODE","spec/12 state root"),C,"server.rs:90-91 joins `{stem}.starting`, `{stem}.supervision.json` outside Home","Confirmed for the servers part; other crates not re-read.")
v(F(157,"drift/SPECCONFLICT","spec/06 vs 01"),C,"spec/06-tools.md:149 'two **server kinds**'; spec/01-principles.md:481 'types, lsp or mcp'","Conflict.")
v(F(159,"defect/ERR","client.rs:280"),C,"see M5","Confirmed.")
v(F(160,"drift/DUP","hook/cache.rs:265"),C,"see M32","Confirmed.")
v(F(161,"drift/DUP","config.rs:230"),C,"see M36","Confirmed.")
v(F(162,"drift/DUP","servers.rs:421"),C,"see M36","Confirmed.")
v(F(167,"defect/ERR","hook/decide/mod.rs:407"),C,"decide/mod.rs:407-410 `(Tool::Server{..}, Ok(plan)) => plan.server_tool(..), _ => ServerTool::Other`","Unreadable plan lets a refused server tool through.")
v(F(168,"drift/DUP","astgrep.rs:136"),C,"astgrep.rs:146 `std::fs::read(..).ok().filter(|b| !super::is_binary(b))`; pattern.rs:173-175 same closure","Copy; unreadable file skipped silently in both.")
v(F(183,"drift/DUP","tools/serve.rs:67"),C,"see M54","Confirmed.")
v(F(184,"defect/ERR","servers.rs:325"),C,"see M56","Confirmed; an invalid role glob would normally be refused at load, so the input needs a glob valid for its loader but not for Globs::new.")
# sampled smells
S=[(0,C,"lifecycle.rs:100,105 `#[serde(default)]` on restarts/notes; control.rs:31","Only records/answers lacking the fields (another Forge build) need it."),
(1,C,"lifecycle.rs:234 Supervisor::label; no `.label()` caller on a Supervisor","Dead."),
(2,C,"proxy.rs:249-250 the same `sup.step(Life::Stopped, ..)` twice, sup dropped after","Dead duplicate line."),
(3,C,"server.rs:113 Fingerprint::as_str; grep finds no caller","Dead."),
(4,C,"socket.rs:168 serve_lines; no caller","Dead."),
(5,C,"socket.rs:99 Bound::path; no caller","Dead."),
(6,C,"hook types.rs:82 `let _ = service.client.unregister(session);` only caller","Leaving discarded."),
(7,C,"client.rs:213 restart; no `.restart()` caller","Dead."),
(8,C,"config.rs:293 + mod.rs:399","Dead branch."),
(9,C,"sdk/lsp.rs:44 only utf-16 offered; relay.rs:93","Unreachable for a conforming server."),
(10,C,"forge-tests/src/lsp.rs:92 only push; no read","Dead field."),
(11,C,"env.rs:148 doc vs pack/test.rs:56 `world.env.tmpdir().join(\"forge-pack-test-..\")`","Doc too narrow."),
(12,C,"sdk/lsp.rs:25 doc vs :38 `let root = uri(&launch.root)`","Doc wrong."),
(13,C,"forge-services/src/lib.rs:1 'the type service per unit'","One per repository."),
(14,C,"policy.rs:6,27; control.rs:3; lifecycle.rs:3 mention a hub","No hub exists."),
(15,C,"client.rs:1 'forge-hooks'","No such crate."),
(17,C,"hook types.rs:104-109 polling register","Lifecycle outside the state enum."),
(20,C,"connections.rs:245; host.rs:92; host.rs:162 `stopping.store(true, ..)`","Three setters."),
(23,C,"sdk types.rs:449-451 `fn lines(&self) -> bool`; rpc.rs:116","Bool for framing."),
(24,C,"running.rs:44","Default fingerprint means not prepared."),
(26,C,"host.rs:168 `unit.unwrap_or_default()`","None and \"\" both root."),
(27,C,"ecosystems/lsp.rs:134 + :320","Unreachable Info arm."),
(29,C,"start.rs:126 `ServiceError::Unknown(name.to_string())` -> 'no bundled tool serves types'","Misleading error; the ledger's quoted literal differs from the code but the point holds."),
(30,C,"config.rs:190-192 placeholders overwritten in prepare at :265-267","Confirmed."),
(31,C,"proxy.rs:114 `std::io::stdin()`, :216 `std::io::stdout()`; client.rs:293,296","Library touches process stdio."),
(32,C,"client.rs:272 `.map_err(|e| ServiceError::Unavailable(e.to_string()))`","Typed error stringified."),
(36,C,"hook types.rs:131-132","Duplicate lookup."),
(38,C,"hook types.rs:44-45","Duplicate assembly."),
(45,C,"python/types.rs:232,261,326","Repeated map."),
(52,C,"config.rs:262","Unreachable fallback."),
(54,C,"see M14","Confirmed."),
(57,U,"sdk/lsp.rs:288","Different purpose from forge-core's stable hashing (see M39 refutation); whether it must live in forge-core is a judgement."),
(60,C,"see M15","Confirmed."),
(62,C,"see M44","Confirmed."),
(66,C,"see M31","Confirmed."),
(70,C,"see M1","Confirmed."),
(71,C,"server.rs:105-109","Confirmed."),
(83,C,"hook types.rs:157-161 Copies::write -> None; type_server.rs:354-357 base None -> vec![]","Every error reads as new."),
(88,C,"sdk/lsp.rs:96-97 `let _ = self.request(\"shutdown\", ..); self.conn.notify(\"exit\", ..)`","exit sent without waiting for the shutdown answer."),
(89,C,"proxy.rs:99, :61","Errors ignored."),
(90,C,"rpc.rs:40, :51","Confirmed."),
(91,C,"socket.rs:118-119, :146-147 `let _ = stream.set_read_timeout(..)`","Ignored."),
(92,C,"docs.rs:75-77","Silently dropped."),
(93,C,"forge-tests/src/lsp.rs:88-93","Confirmed."),
(94,C,"sdk/lsp.rs:40 `std::process::id()`","Confirmed."),
(95,C,"servers.rs:416 `json!({\"command\": \"sh\", \"args\": [..], \"alwaysLoad\": true})`","Claude Code .mcp.json shape outside host."),
(97,C,"hook types.rs:30","Bare durations."),
(103,C,"client.rs:302 `[0u8; 8192]`","Bare literal."),
(104,C,"connections.rs:259","Bare 200 ms."),
(106,C,"start.rs:42 Running; types/running.rs:18 Running","Two pub Running."),
(107,C,"client.rs:124","Misleading name."),
(108,C,"types/service/mod.rs:81","Service is one instance."),
(113,C,"rpc.rs:100-161","Over 60 lines."),
(115,C,"lib.rs:21-32 pub mod child/control/rpc/socket; only launch and lock used outside","Confirmed."),
(123,C,"socket.rs:31 link; no caller","Dead."),
(127,C,"host/hooks.rs:93 `_ => Vec::new()`","Catch-all."),
(128,C,"host/wire.rs:110","Catch-all."),
(143,C,"start.rs:190 vs error.rs:46","Duplicate text."),
(148,C,"sdk types.rs:227 `.is_none_or(|f| holds(f, q, sep))`","Unanswered counts as holding."),
(149,C,"start.rs:59-64, :76-78","Confirmed."),
(166,C,"machine.rs:186-194","Silently skipped."),
(172,C,"sdk/lsp.rs:352 `.cloned().unwrap_or_default()`","Empty languageId."),
(173,C,"child.rs:38-41 sink","Confirmed."),
(175,C,"server.rs:147 `let _ = writeln!`","Confirmed."),
(176,C,"start.rs:97 `let _ = control::stop(..)`","Confirmed."),
(178,C,"connections.rs:92-94 `.lock().ok()?`, :106 `unwrap_or(0)`","Confirmed."),
(179,C,"file_uri.rs:14","Documented fallback; confirmed."),
(186,C,"sdk/lsp.rs:192 `self.root.1` (repository URI)","Comment says workspace folder."),
]
import json
d=json.load(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/fam/g05-servers.json'))
for i,verd,ev,why in S:
    x=d['findings'][i]
    v(f"F{i} [smell/{x['code']}] {x['at']}: {x['what'][:120]}",verd,ev,why)
missed=[
 "COPY crates/forge-services/src/serve.rs:102-105 (LspProxy) re-does types::client::ensure (Starter::ensure + TypesClient::new + load mapped to ServiceError::Unavailable) with load(None) instead of the config fingerprint: a fourth implementation of 'starting the type service under its lifecycle'.",
 "DEAD crates/forge-services/src/server.rs:46-48: the ServerName::Mcp arm of serve_args has no caller path (no Starter ever ensures an MCP server; ServerName::Mcp is built only in forge-app report/sources/machine.rs:187 for status).",
 "ERR/DR12 crates/forge-services/src/start.rs:130: Starter::ensure calls sup.step(Event::SwitchedOff, ..) and drops the returned effects; for a Ready/Starting record lifecycle.rs:135 returns Effect::Stop, which nothing performs (a decision's effect silently discarded; the record is saved as Disabled anyway).",
 "DEFECT crates/forge-services/src/lifecycle.rs:136-139 arm order: (State::Disabled, _) precedes (_, Event::Answering), so a Disabled record stays Disabled even when a running service answers with the wanted fingerprint; Starter::ensure then returns Err(Disabled) for a service that is up (input: FORGE_SERVERS=off forge check, then a SessionStart starts the service via the hook, then forge check with servers on -> refused, notes silently dropped by servers.rs:127).",
 "DEFECT bypass of the restart limit: the SessionStart hook (forge-app hook/runtime/types.rs:91-121) never reads the supervision record, and lifecycle.rs:139 `(_, Event::Answering(..)) => Ready` turns a GaveUp/Failed record back to Ready at the next Starter::ensure; 06.118's gave-up is undone by any session start.",
 "SMELL crates/forge-services/src/types/service/mod.rs:355-356: Request::Served guard computes self.not_by(&slot, &by) twice and unwrap_or_default()s an Option it has just matched Some.",
 "DOC crates/forge-services/README.md:31 names 'forge-hooks' SessionEnd' and the Leaving result; no forge-hooks crate exists and the only caller discards Leaving.",
 "DEFECT crates/forge-services/src/types/service/relay.rs:81-104: a relayed client notification carrying \"id\": null (e.g. didOpen/didChange) misses its (…, None) arm and is forwarded to the server as a request; its document is then not recorded in Docs, so a restarted server is not shown it (06.137).",
 "DEFECT crates/forge-ecosystems/src/type_server.rs:357-364 diagnose: shows the base text with self.server.show (bypassing texts) and then `?` on diagnostics; on that error the server keeps the base text while texts holds the previous one (same mechanism as F33, in the language-independent skeleton).",
 "DIFFERENCE crates/forge-services/src/types/config.rs:229-231 lone_placeholder (and served.rs:250) accept a name with whitespace or empty-after-trim rules differently from forge-core template::parts (which treats '{a b}' as literal text): '{a b}' is a lone placeholder for config/served but literal for template::render."
]
json.dump({"verdicts":V,"missed":missed},open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/ver/g05-servers.json','w'),indent=1,ensure_ascii=False)
from collections import Counter
print(len(V),Counter(x['verdict'] for x in V),len(missed))
