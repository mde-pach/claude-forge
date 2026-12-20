# Canonical multi-implementation concepts of g05-servers, read from code (not labels).
# Each: concept, owner_now, owner_should, implementations [(path:line, kind, label)], differences, enforce, rows (keys mapped here)

S = "crates/forge-services/src/"
E = "crates/forge-ecosystems/src/"
K = "crates/forge-sdk/src/"
A = "crates/forge-app/src/"

M = []
def m(concept, owner_now, owner_should, impls, differences, enforce, extra_keys=()):
    M.append(dict(concept=concept, owner_now=owner_now, owner_should=owner_should,
                  implementations=impls, differences=differences, enforce=enforce, keys=list(extra_keys)))

m("byte offset of an LSP position",
  "none (three implementations)",
  "forge-sdk `lsp` module: one `Pos` (line, UTF-16 character) with `from_json` and `offset_in(text, encoding)`; forge-ecosystems and forge-services both depend on forge-sdk",
  [E+"lsp.rs:213 index_of (copy)", K+"lsp.rs:253 edited::offset closure (copy)", S+"types/service/docs.rs:83 offset (copy)",
   E+"lsp.rs:185 Pos::from_json (reads line/character, copy of the reading part)"],
  ["position without `line` or `character`: docs.rs offset reads 0 (the change lands at the text start); sdk edited returns None and the whole formatting answer is dropped; Pos::from_json returns None and the location is skipped",
   "a server that negotiated `positionEncoding: utf-8`: only docs.rs honours it (relay.rs:93); index_of and edited always count UTF-16 units",
   "character in the middle of a surrogate pair (`\U0001F600x`, character 1): all three round up to byte 4 (agree)",
   "line past the last line: all three give text.len() (agree)"],
  "make `forge_sdk::lsp::Pos` the only type with `from_json` and the only `offset_in`; delete index_of/offset/edited's closure; CI pattern check: `len_utf16()` only in crates/forge-sdk/src/lsp.rs and forge-ecosystems/src/lsp.rs::position",
  [E+"lsp.rs:213", K+"lsp.rs:250", S+"types/service/docs.rs:83", E+"lsp.rs:185"])

m("JSON value as a list",
  "forge-sdk lsp::list (pub)",
  "forge-sdk lsp::list",
  [K+"lsp.rs:356 list (owner, pub but used only in forge-sdk)", E+"lsp.rs:307 as_array (byte-for-byte copy)"],
  ["none: identical bodies (null -> [], array -> itself, other -> [other])"],
  "delete as_array, call forge_sdk::lsp::list; CI pattern check for `Value::Null => Vec::new(), other => vec![other.clone()]` outside forge-sdk/src/lsp.rs",
  [K+"lsp.rs:356", E+"lsp.rs:307"])

m("diagnostic of an LSP diagnostic",
  "none: forge-ecosystems lsp::diagnostic and forge-tools served::output each read the LSP JSON",
  "forge-sdk lsp: one `Diagnostic::from_lsp(path, &Value)` giving the typed forge_sdk Diagnostic (1-based line/column, severity, code, message); served::output renders its line/JSON from the typed value",
  [E+"lsp.rs:316 diagnostic (copy)", "crates/forge-tools/src/served.rs:172 output (inline read of range/code/message, copy)",
   "crates/forge-tools/src/served.rs:272 level (severity read, copy)", E+"typescript/tsserver.rs:153 TsServer::diagnostics (tsserver protocol, message join copied)"],
  ["message \"Cannot find name\\nDid you mean x?\": type-service diagnose reports \"Cannot find name Did you mean x?\" (lines joined by ' '), a served operation reports \"Cannot find name\" (first line only)",
   "severity 3 or 4: lsp::diagnostic maps to Info; served::level looks up levels[\"3\"] / levels[\"*\"] (the tool file decides) — two different severity models for one JSON",
   "missing severity: both Error / level of \"1\" (agree)",
   "code as number 2304: both \"2304\" (agree)"],
  "forge-tools takes `forge_sdk::types::Diagnostic` from the SDK reader; CI pattern check: `[\"range\"][\"start\"]` only in crates/forge-sdk/src/lsp.rs",
  [E+"lsp.rs:316", "crates/forge-tools/src/served.rs:172", "crates/forge-tools/src/served.rs:272", E+"typescript/tsserver.rs:153"])

m("diagnostic severities that count",
  "two deciders",
  "forge-services types/diag.rs counts (the one that knows `warnings`); the protocol returns every diagnostic with its severity",
  [S+"types/diag.rs:8 counts (owner)", E+"lsp.rs:130 Lsp::diagnostics filter severity<=2 (copy)", E+"typescript/tsserver.rs:161 skips suggestion/message (copy)"],
  ["an LSP Information diagnostic (severity 3): dropped by forge-ecosystems before counts sees it, so counts' Info arm and lsp::diagnostic's Info arm are dead for LSP servers; agree on the result today",
   "nothing keeps them so: a request asking hints/info (a future `warnings: info`) would get nothing from LSP servers but suggestions from none"],
  "remove the `<= 2` filter and tsserver's `continue`; make counts the one predicate (pub(crate) in forge-services)",
  [S+"types/diag.rs:8", E+"lsp.rs:130"])

m("pull diagnostics request of a file",
  "forge-sdk Lsp::asked (inline)",
  "forge-sdk Lsp: one pub `pull(file) -> Pending`",
  [K+"lsp.rs:204 Lsp::asked (inline request)", E+"lsp.rs:82 Lsp::report (copy)"],
  ["none: same `textDocument/diagnostic` params"],
  "add Lsp::pull in forge-sdk and use it in both; ecosystems wrapper keeps no request builder",
  [K+"lsp.rs:204", E+"lsp.rs:82"])

m("what a server is told when a file changed on disk",
  "none: forge-sdk Lsp's TypeServer::changed and forge-ecosystems TypeService::changed decide separately",
  "forge-sdk: one `changed` decision over the protocol (shown & exists -> re-sync; shown & gone -> close; not shown -> changed_on_disk), the TypeService delegating",
  [K+"lsp.rs:309 Lsp::changed (TypeServer impl)", E+"type_server.rs:296 TypeService::changed (copy)",
   K+"lsp.rs:146 Lsp::changed_on_disk (LSP protocol)", E+"typescript/tsserver.rs:145 TsServer::changed_on_disk (tsserver protocol)"],
  ["a file shown to the server (asked once) then deleted: sdk Lsp sends didClose; TypeService sends nothing and keeps the old text in `texts`, so ty / the TS server keep resolving imports of the deleted module",
   "a file never shown, deleted: LSP sends didChangeWatchedFiles type 3; tsserver sends nothing (protocol difference, no `close` of an unopened file)"],
  "one default method on the SDK trait the protocols implement; TypeService::changed removed (it calls the protocol's)",
  [K+"lsp.rs:309", E+"type_server.rs:296", K+"lsp.rs:146", E+"typescript/tsserver.rs:145"])

m("what a server was shown (record of shown texts)",
  "none: three records",
  "the protocol layer (forge-sdk Lsp.versions / TsServer.shown), read by TypeService through `Protocol::shown(file) -> Option<hash>`; TypeService.texts deleted",
  [E+"type_server.rs:74 TypeService.texts (+ :94 sync, :104 show)", K+"lsp.rs:20 Lsp.versions (+ :103 show, :131 sync)", E+"typescript/tsserver.rs:43 TsServer.shown (+ :107 show, :140 is_open)",
   S+"types/service/relay.rs:174 Service::show (relayed documents shown through Lsp::show, bypassing TypeService.texts)",
   E+"python/types.rs:225 ask_types / :258 probed / :325 errors_of / :97 unimportable / "+E+"type_server.rs:359 diagnose (call server.show directly)"],
  ["Python::check fails after showing an overlay (a typeDefinition timeout): `texts` still holds the disk text, the next sync of the unchanged file sends nothing, so the server keeps answering on the overlay with `__forge_t` bindings and shifted positions",
   "an editor relayed through `forge serve lsp python` has src/a.py open with unsaved edits: Lsp.versions has the editor's text, TypeService.texts the disk text; a type question on a.py syncs nothing and is answered on the editor's text"],
  "TypeService.server private behind TypeService::show/sync only, or texts removed and sync asks the protocol; CI pattern check: `.server.show(` only in type_server.rs",
  [E+"type_server.rs:74", E+"type_server.rs:94", E+"type_server.rs:104", K+"lsp.rs:20", K+"lsp.rs:103", K+"lsp.rs:131", E+"typescript/tsserver.rs:43", E+"typescript/tsserver.rs:107", E+"typescript/tsserver.rs:140", E+"typescript/tsserver.rs:176", S+"types/service/relay.rs:174", K+"lsp.rs:141", E+"lsp.rs:109"])

m("served operation asked of a server (its ask and absolute files)",
  "forge-sdk lsp::absolute + Lsp::served; copied in TypeService::served",
  "forge-sdk: `Asked.ask: ServedAsk` (not Option) and one `served(root, asked)` the TypeService delegates to its protocol with",
  [K+"lsp.rs:327 Lsp::served (owner)", E+"type_server.rs:370 TypeService::served (identical body)", K+"types.rs:342 Asked.ask Option (None = WorkspaceDiagnostic)", K+"lsp.rs:344 absolute", "crates/forge-tools/src/served.rs:76 (only producer, always Some)"],
  ["files joined under different roots: TypeService under its canonical root (type_server.rs:89), sdk Lsp under launch.root as given: a repository reached through a symlink (macOS /tmp -> /private/tmp) gets ServedFile paths under /private/tmp from a server with type-service code, and served::output's strip_prefix(run_dir) keeps none of them",
   "ask None: both default to WorkspaceDiagnostic (agree; the default is decided twice)"],
  "make `ask` a plain ServedAsk (serde default WorkspaceDiagnostic in one place); TypeService::served calls `self.server.served(...)` through the sdk helper only",
  [K+"lsp.rs:327", E+"type_server.rs:370", K+"types.rs:342", K+"lsp.rs:344", K+"lsp.rs:285", E+"lsp.rs:43", E+"lsp.rs:113"])

m("short name of a server and its start failure",
  "forge-sdk Lsp::start/describe",
  "forge-sdk: `TypesServer::short_name()` and `ServerError::did_not_start(name, e)`",
  [K+"lsp.rs:33 Lsp::start (did_not_start)", K+"lsp.rs:81 Lsp::describe (first word)", E+"typescript/tsserver.rs:67 TsServer::start (copy of both)"],
  ["none: both `name.split(' ').next()` and `{name} did not start: {e}`"],
  "one constructor in forge-sdk; ServerError::Failed built from it only",
  [K+"lsp.rs:33", K+"lsp.rs:81", E+"typescript/tsserver.rs:67", K+"lsp.rs:265"])

m("text with LSP edits applied",
  "none",
  "forge-sdk lsp: one `apply_edits(text, edits, encoding)` (array order kept for same-position inserts), docs.rs applying each content change with it",
  [K+"lsp.rs:250 edited (TextEdit[])", S+"types/service/docs.rs:65 Doc::apply (TextDocumentContentChangeEvent)"],
  ["formatting answer [{0:0-0:0 \"a\"}, {0:0-0:0 \"b\"}] on \"x\": LSP gives \"abx\", edited gives \"bax\" (stable sort reversed)",
   "range whose end is before its start: edited returns None (the whole answer dropped); Doc::apply ignores that change silently and the relayed text drifts from the client's",
   "position offsets differ for a missing line/character (see byte offset of an LSP position)"],
  "both call the SDK function; CI pattern check `replace_range(` only in forge-sdk/src/lsp.rs within server code",
  [K+"lsp.rs:250", S+"types/service/docs.rs:65", S+"types/service/docs.rs:30"])

m("hash of a text or bytes",
  "forge-core hash (Sha256Hex)",
  "forge-core hash",
  ["crates/forge-core/src/hash.rs:47 Sha256Hex::of_bytes (owner)", K+"lsp.rs:288 hash (std DefaultHasher, copy)", S+"server.rs:104 Fingerprint::of (sha256 + hex by hand, copy)"],
  ["DefaultHasher vs SHA-256: the sdk hash only compares texts in one process (no persisted value), Fingerprint is persisted in records and pings; same bytes give the same Fingerprint as Sha256Hex::of_bytes(version + \"\\n\" + json)"],
  "Fingerprint::of = Sha256Hex::of_bytes; drop the sha2 dependency of forge-services; clippy disallowed_types `std::collections::hash_map::DefaultHasher` outside forge-core",
  [K+"lsp.rs:288", S+"server.rs:104", S+"server.rs:100"])

m("16-hex id of a path",
  "forge-core RepoId::of_physical_path",
  "forge-core (one `short_id(path)`)",
  ["crates/forge-core/src/world/home.rs:33 RepoId::of_physical_path (owner)", S+"socket.rs:26 address (copy: sha256 of encoded bytes, first 8 bytes hex)",
   "crates/forge-tests/src/state.rs:16 repo_id (test copy)"],
  ["product copies agree; the harness hashes display() (lossy) and falls back to the unresolved path when canonicalize fails (product errors): a non-UTF-8 repository path gives another id in the harness"],
  "socket::address calls the core function; forge-tests keeps an independent oracle by design (INV8) but should hash the same bytes",
  [S+"socket.rs:22", S+"socket.rs:19"])

m("JSON-RPC message envelope",
  "forge-sdk JsonRpc (message, error, answer)",
  "forge-sdk JsonRpc: add `result(id, value)` and `notification(method, params)`",
  [K+"types.rs:501 JsonRpc::message (owner)", K+"types.rs:495 JsonRpc::error", K+"types.rs:479 JsonRpc::answer",
   S+"types/service/relay.rs:46 listen (notification inline)", S+"types/service/relay.rs:84 shutdown result inline", S+"types/service/relay.rs:112 result inline", S+"types/service/relay.rs:140 initialize result inline",
   "crates/forge-tests/src/lsp.rs:72 notify / :79 request (test)"],
  ["none today: identical `{\"jsonrpc\":\"2.0\",...}` objects; nothing keeps the four inline copies in step"],
  "relay.rs builds every envelope through JsonRpc; CI pattern check `\"jsonrpc\": \"2.0\"` only in forge-sdk/src/types.rs (product)",
  [K+"types.rs:501", K+"types.rs:495", K+"types.rs:479", S+"types/service/relay.rs:46", S+"types/service/relay.rs:74", S+"types/service/relay.rs:128", S+"types/service/relay.rs:41"])

m("kind of a JSON-RPC message",
  "forge-sdk JsonRpc::incoming",
  "forge-sdk JsonRpc::incoming (a `kind(msg)` the MCP proxy and the relay use too)",
  [K+"types.rs:509 JsonRpc::incoming (owner)", S+"mcp/proxy.rs:125 answer_id (copy)", S+"mcp/proxy.rs:140 Session::client_line (copy)", S+"types/service/relay.rs:74 Service::relay match on (method, id) (copy)", "crates/forge-tests/src/lsp.rs:79 Lsp::request (test)"],
  ["server line {\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{...}}: answer_id gives Some(Null) and the proxy marks a starting server ready; JsonRpc::incoming treats it as Other",
   "an answer with a string id (MCP allows it): answer_id treats it as an answer; incoming (i64 ids only) as Other",
   "a client message with method and `id: null`: client_line counts it in flight; incoming treats it as a notification",
   "a server-to-client request (id and method): the test client drops it without answering (a server waiting on it blocks)"],
  "one classifier in forge-sdk returning an enum (Request/Answer/Notice/Other) for any id type; proxy and relay match on it",
  [K+"types.rs:509", S+"mcp/proxy.rs:125", S+"mcp/proxy.rs:140", S+"mcp/proxy.rs:155"])

m("one Content-Length framed message read",
  "forge-services rpc::read_body",
  "forge-services rpc::read_body (product); the harness keeps its own reader by INV8 but must read the same grammar",
  [S+"rpc.rs:23 read_body (owner)", S+"rpc.rs:50 read_frame (delegate, non-JSON -> null)", S+"child.rs:48 Framing::read (delegate, lossy text)", "crates/forge-tests/src/lsp.rs:44 read (test copy)"],
  ["frame \"content-length: 2\\r\\n\\r\\n{}\": product reads {} (header case-insensitive); the harness reads a 0-byte body, fails JSON, its reader thread stops and every later request panics \"no answer\"",
   "a blank line before any header: product skips it, harness ends the headers",
   "a non-JSON body: read_frame gives null, the harness ends the stream",
   "unparsable Content-Length: product reads on to the next header block; harness returns None"],
  "rpc read/write pub(crate); harness grammar aligned (case-insensitive header)",
  [S+"rpc.rs:23", S+"rpc.rs:50", S+"child.rs:48", S+"child.rs:26"])

m("one Content-Length framed message written",
  "forge-services rpc::write_frame",
  "forge-services rpc::write_frame",
  [S+"rpc.rs:55 write_frame (owner)", S+"child.rs:69 Input::send Frame arm (copy)", "crates/forge-tests/src/lsp.rs:65 Lsp::send (test copy)"],
  ["none: same header and body bytes"],
  "Input::send calls write_frame/write_line by Framing; rpc functions pub(crate)",
  [S+"rpc.rs:55", S+"child.rs:69"])

m("one JSON line written",
  "forge-services rpc::write_line",
  "forge-services rpc::write_line",
  [S+"rpc.rs:63 write_line (owner)", S+"child.rs:78 Input::send Line arm (copy)", S+"mcp/proxy.rs:98 send (copy, errors ignored)", S+"socket.rs:120 call_while (copy)", S+"socket.rs:148 opened (copy)", S+"socket.rs:191 serve_lines (dead copy)", "crates/forge-tests/src/serve.rs:75 ask_socket (test)"],
  ["proxy::send drops write errors: a closed Claude Code stdout keeps the proxy running; the others return the error",
   "bytes written agree"],
  "every writer calls write_line; CI pattern check `push(b'\\n')` only in rpc.rs",
  [S+"rpc.rs:63", S+"mcp/proxy.rs:98"])

m("one JSON-line call on a socket",
  "forge-services socket::opened / call_while (two bodies)",
  "forge-services socket: one `Exchange` (connect, timeouts, write_line, read_line, reader kept) that call, call_while, hold and relay use",
  [S+"socket.rs:105 call (delegate)", S+"socket.rs:111 call_while (copy)", S+"socket.rs:140 opened (copy)", S+"types/client.rs:278 relay (third copy of the exchange)", "crates/forge-tests/src/serve.rs:75 ask_socket (test)"],
  ["opened drops its BufReader after the answer: bytes the service sent past the answer are lost to the holder; relay keeps its reader (it must, frames follow); call_while re-reads after timeouts while `more`",
   "set_read_timeout failure: ignored in call_while/opened (the call then blocks unbounded); relay sets none",
   "the harness uses START_SECS (a start wait) as the per-answer read timeout"],
  "one private exchange function; socket module pub(crate)",
  [S+"socket.rs:105", S+"socket.rs:111", S+"socket.rs:140", S+"types/client.rs:278"])

m("JSON-line requests served on a connection",
  "forge-services connections::serve (live)",
  "connections::serve; delete socket::serve_lines",
  [S+"types/service/connections.rs:145 serve (owner)", S+"socket.rs:168 serve_lines (dead copy)"],
  ["serve_lines is generic and has no caller; serve adds held sessions and the relay switch"],
  "delete serve_lines",
  [S+"types/service/connections.rs:145", S+"socket.rs:168"])

m("framing of messages to a server",
  "forge-sdk Wire::lines (bool) + forge-services child::Framing (enum)",
  "forge-sdk: `Wire::framing() -> Framing` (the enum moves to forge-sdk), forge-services uses it as given",
  [K+"types.rs:451 Wire::lines (bool)", S+"child.rs:26 Framing (enum)", S+"rpc.rs:116 bool -> Framing conversion", E+"typescript/tsserver.rs:21 TsserverFraming::lines"],
  ["none in behaviour: one choice in two representations (DR4)"],
  "one enum in forge-sdk",
  [K+"types.rs:449", K+"types.rs:451", E+"typescript/tsserver.rs:18", E+"typescript/tsserver.rs:21"])

m("health of the server on a socket (ping answer)",
  "two readers: control::ping (Health) and TypesClient::ping (Status)",
  "forge-services types: one `Status`/`Response` type; control's Health/Answer/Control removed (the type service is the only socket server)",
  [S+"control.rs:44 ping (Health)", S+"control.rs:25 Health (subset of Status)", S+"control.rs:36 Answer (subset of Response)", S+"control.rs:16 Control (subset of Request)",
   S+"types/client.rs:144 TypesClient::ping (Status)", S+"types/mod.rs:126 Status", S+"types/mod.rs:153 Response", S+"types/mod.rs:42 Request"],
  ["control::ping sends {\"op\":\"ping\"} without a unit and reads the service's own status; TypesClient::ping always sends `unit` (\"\" for the root) and reads that unit's status, whose fingerprint is Fingerprint::default() when unprepared",
   "Health has serde(default) notes, Status serde(default) answered/notes: two readers of one answer format (DR9)"],
  "control reads types::Response; delete Health/Answer; Control replaced by Request::Ping/Stop",
  [S+"control.rs:44", S+"control.rs:25", S+"control.rs:36", S+"control.rs:16", S+"types/client.rs:144", S+"types/mod.rs:126", S+"types/mod.rs:153", S+"types/mod.rs:42"])

m("stopping the server on a socket",
  "two: control::stop and TypesClient::stop",
  "forge-services: one stop (TypesClient::stop or control::stop), Starter using it",
  [S+"control.rs:54 stop", S+"types/client.rs:218 TypesClient::stop (copy)", S+"start.rs:95 Starting::stop (delegate, error dropped)"],
  ["control::stop sends an unaddressed stop and ignores the answer's failure; TypesClient::stop sends it addressed to its unit, fails on a `failure` answer, and waits `socket_gone` from its own waits",
   "both then poll the socket's disappearance with wait_gone"],
  "keep one; the other removed",
  [S+"control.rs:54", S+"types/client.rs:218", S+"start.rs:95"])

m("waiting by polling until a deadline",
  "none: hand-written loops",
  "forge-core (the Clock port): `Clock::poll_until(deadline, every, f)`; numbers from forge_services::policy",
  [S+"child.rs:151 Child::end", S+"control.rs:61 wait_gone", S+"lock.rs:19 StartLock::take", S+"start.rs:163 Starter::spawn", A+"hook/runtime/types.rs:104 start", A+"pack/judge.rs:94 wait_loaded (500 ms)", S+"types/service/connections.rs:258 answer (200 ms recv_timeout)", "crates/forge-tests/src/process.rs:64 poll (test)"],
  ["poll intervals: WAITS.poll 20 ms (services), HOOK_WAITS.poll (hook), 500 ms (judge), 200 ms (connections)",
   "Instant::now/std::thread::sleep read directly in library crates (DR6: the clock is a port)"],
  "clippy disallowed_methods `std::thread::sleep` and `std::time::Instant::now` outside forge-core; one poll helper",
  [S+"child.rs:151", S+"control.rs:61", A+"pack/judge.rs:94"])

m("the server with a fingerprint answering (start of a socket server)",
  "forge-services Starter::ensure + Starter::spawn",
  "forge-services Starter::ensure (the lifecycle's one runtime for starters)",
  [S+"start.rs:119 Starter::ensure (owner)", S+"start.rs:163 Starter::spawn (owner)", A+"hook/runtime/types.rs:91 start (copy: own lock, ping, spawn_detached, poll)",
   S+"types/client.rs:260 ensure (glue)", A+"servers.rs:110 ensure_types (delegate)", A+"check.rs:217 Checker::start_types (delegate)", S+"serve.rs:102 serve LspProxy (delegate)"],
  ["a type service of another Forge build still answering: SessionStart registers with it (register succeeds) where Starter::ensure would stop and replace it (fingerprint mismatch)",
   "a gave-up or disabled supervision record: the hook ignores it and starts the service; Starter refuses",
   "the hook writes no supervision record: forge status reports `absent` for a service the hook started and that runs (until a ping)",
   "ready check: hook = `register` succeeds; Starter = ping with the wanted fingerprint"],
  "StartLock, ServerName::serve_args and spawn of `serve types` pub(crate) in forge-services; the hook calls Starter::ensure with HOOK_WAITS and its budget",
  [S+"start.rs:119", S+"start.rs:163", A+"hook/runtime/types.rs:91", S+"types/client.rs:260", A+"servers.rs:110", A+"check.rs:217"])

m("whether servers are switched off",
  "forge-core Env::servers reads it; four sites decide on it",
  "forge-services lifecycle (Event::SwitchedOff) through Starter only; Starter::of the one reader",
  ["crates/forge-core/src/world/env.rs:228 Env::servers (reader)", S+"serve.rs:90 serve (decides)", S+"start.rs:129 Starter::ensure (decides, records Disabled)", S+"start.rs:198 Starter::status (decides)", A+"hook/runtime/types.rs:93 start (decides)"],
  ["serve() refuses without touching the record; ensure() records `disabled` in the persisted supervision record (sticky, see DR10 finding); status() reports disabled without reading the record; the hook returns silently",
   "after FORGE_SERVERS=off then on: status says the record's `disabled` while servers are on"],
  "CI pattern check: `.servers()` only in forge-services/src/start.rs; serve() asks the Starter",
  [S+"serve.rs:89", "crates/forge-core/src/world/env.rs:228", S+"start.rs:107"])

m("error of a server that is not running (refusal or state as an error)",
  "forge-services ServiceError::refused",
  "forge-services ServiceError: `ServiceError::of_state(state, label)`; the instance returns ServiceError, not String",
  [S+"error.rs:87 ServiceError::refused (owner)", S+"start.rs:149 Starter::ensure state -> error (copy)", S+"mcp/proxy.rs:103 ended (copy)", S+"types/service/mod.rs:214 Service::supervise (Refusal -> text, copy)", S+"types/service/mod.rs:72 Slot::failure + :192 Service::server texts (copy)"],
  ["Disabled: ServiceError says \"servers are switched off (FORGE_SERVERS=off)\", Service::supervise \"servers are switched off\"",
   "GaveUp: ServiceError \"{label} stopped too often and is not started again: {why}\", Service::server \"{label} did not start: {why}\"",
   "an MCP server ending Absent/Starting/Ready: proxy::ended says \"{label} did not start: absent\""],
  "Service::server returns Result<_, ServiceError>; text only in error.rs",
  [S+"error.rs:87", S+"mcp/proxy.rs:103", S+"types/service/mod.rs:214", S+"types/service/mod.rs:72", S+"types/service/mod.rs:192"])

m("failure of a request for a slot the unit does not have",
  "none: decided by the host and again by the instance",
  "Host::route (the instance is handed only configured slots)",
  [S+"types/service/host.rs:208 Host::route", S+"types/service/host.rs:174 Host::on_job RelayOpen (\"no server serves X here\")", S+"types/service/mod.rs:117 Service::on_job RelayOpen (same text)",
   S+"types/service/mod.rs:192 Service::server (\"has no X language\")", S+"types/service/mod.rs:379 Service::not_by (\"has no X server\")", S+"types/service/mod.rs:388 Service::unavailable (Failed vs UnknownLanguage)"],
  ["agree today (Served -> Failed \"has no {slot} server\", Types/Diagnostics -> UnknownLanguage \"has no {slot} language\"); `not_by` is computed twice in handle's guard and body"],
  "instance-side checks removed; route the one place",
  [S+"types/service/host.rs:208", S+"types/service/host.rs:154", S+"types/service/mod.rs:117", S+"types/service/mod.rs:379", S+"types/service/mod.rs:388", S+"types/service/mod.rs:326"])

m("what a changed file does to the servers",
  "Host::changed (environment reset) + Service::changed (re-send)",
  "Host::changed decides reset; Service::changed only re-sends watched files",
  [S+"types/service/host.rs:390 Host::changed (owner of reset)", S+"types/service/mod.rs:398 Service::changed (dead copy of the reset branch)"],
  ["Service::changed's environment branch can never match: TypesConfig::instance sets environment to Globs::default()"],
  "delete the branch; `environment` not in the instance config",
  [S+"types/service/host.rs:390", S+"types/service/mod.rs:398", S+"types/config.rs:286"])

m("whether a path is a type server's watched file",
  "none: three predicates",
  "forge-packs TypesServe::watches(path) (the model documents `empty: any`)",
  ["crates/forge-check/src/run/base.rs:201 shown::watched", "crates/forge-tools/src/served.rs:51 watched", S+"types/service/mod.rs:410 Service::changed watched",
   "crates/forge-packs/src/model/tool_serve.rs:195 TypesServe.watch (doc: empty = any)"],
  ["a tool file whose serve.types has no `watch` (valid, default []): the service re-sends every changed file; served.rs drops every overlay entry (and returns None for a stdin ask), and base.rs shown() finds no watched changed file and asks the server for the base with the current disk text — the change's own diagnostics read as already at base and are dropped"],
  "make `watch` private with `TypesServe::watches`; CI pattern check `watch.iter().any` outside forge-packs",
  ["crates/forge-check/src/run/base.rs:190", "crates/forge-tools/src/served.rs:26"])

m("type service client of a unit (place + client)",
  "none: assembled at each site",
  "forge-services: `TypesClient::of(world, root, unit, waits)` (Place::of pub(crate))",
  [S+"types/running.rs:28 Running::new / :36 socket", A+"hook/runtime/types.rs:42 Service::of (copy)", A+"types.rs:14 types (copy)", A+"pack/judge.rs:86 types_socket (copy)", A+"servers.rs:117 ensure_types (copy)", S+"serve.rs:83 ServeWorld::place (delegate)"],
  ["none: Place::of(home, root, Types, tmpdir) then TypesClient::new(socket, unit, waits) at each"],
  "Place::of and TypesClient::new pub(crate); one constructor",
  [S+"types/running.rs:28", S+"types/running.rs:36", A+"hook/runtime/types.rs:42", A+"hook/runtime/types.rs:36", A+"types.rs:14", A+"pack/judge.rs:86", S+"serve.rs:83", S+"types/running.rs:18", S+"types/running.rs:41"])

m("slot a type-service tool is asked in",
  "forge-packs Tool::server_slot",
  "forge-packs Tool::server_slot",
  ["crates/forge-packs/src/model/support.rs:474 Tool::server_slot (owner)", S+"types/config.rs:262 prepare fallback to types.language (unreachable copy)", A+"hook/runtime/types.rs:131 service_language (copy: serve.types.language)", "crates/forge-check/src/run/jobs.rs:160 (copy: serve.types.language)"],
  ["a language whose types tool has serve.types but no type-service code: server_slot gives the tool id (the host keys the slot by it); the hook asks `diagnostics` and forge-check asks `types` with serve.types.language, and the host answers UnknownLanguage -> a forge-failure note"],
  "TypesServe.language private; consumers ask Tool::server_slot; CI pattern check `types.as_ref()?.language`",
  [A+"hook/runtime/types.rs:131", S+"types/config.rs:235", "crates/forge-packs/src/model/support.rs:474"])

m("tools and units whose type service a rule needs",
  "forge-model RuleInUnit::type_tools / asks_types / Plan::type_units",
  "forge-model RuleInUnit::type_tools (one answer: tools by reason) read by every consumer",
  ["crates/forge-model/src/plan.rs:239 RuleInUnit::type_tools (owner)", "crates/forge-model/src/plan.rs:232 RuleInUnit::asks_types", "crates/forge-model/src/plan.rs:521 Plan::type_units", "crates/forge-packs/src/model/items.rs:505 Enforcement::asks_types (primitive)", "crates/forge-packs/src/model/items.rs:484 Enforcement::served_tools (primitive)",
   A+"pack/project.rs:123 type_project (copy)", A+"pack/judge.rs:227 served (copy)", A+"hook/runtime/types.rs:166 asked (copy)"],
  ["a rule whose only type need is a served operation (ruff lint served): type_tools gives [ruff]; type_project gives None, so no serve.types.tests project is written for its pack test cases",
   "an enforcement not in effect in the case project (its `when` fails): judge::served counts it (every enforcement), the plan does not",
   "a typecheck `run` of a tool other than the language's types tool (mypy where ty serves python): the plan starts the unit's service at SessionStart, the hook's `asked` never asks it",
   "out.dedup() removes only adjacent repeats: [T(language), U, T] keeps T twice (consumer servers.rs:165 dedups again, so no effect today)"],
  "Enforcement::asks_types takes the unit's language, not a bool; pack test and hook read RuleInUnit::type_tools; CI pattern check `asks_types(true)`",
  ["crates/forge-model/src/plan.rs:239", "crates/forge-model/src/plan.rs:232", "crates/forge-model/src/plan.rs:521", "crates/forge-packs/src/model/items.rs:505", "crates/forge-packs/src/model/items.rs:484", A+"pack/project.rs:123", A+"pack/judge.rs:227", A+"hook/runtime/types.rs:166"])

m("whether an operation is answered by its server",
  "none: `served.is_some()` inline",
  "forge-packs model: `Operation::is_served()` / `Tool::serves(op)`",
  ["crates/forge-packs/src/load/checks.rs:256 served_ops (by name string)", "crates/forge-packs/src/model/items.rs:487 served_tools closure", "crates/forge-check/src/run/base.rs:197 shown", "crates/forge-tools/src/served.rs:27 ask (decl().served.as_ref()?)"],
  ["none today; checks.rs parses the tool id and finds the op by text (DR1)"],
  "one model method; CI pattern check `served.is_some()`",
  ["crates/forge-packs/src/load/checks.rs:256", "crates/forge-packs/src/load/support/tool.rs:179"])

m("waits capped by a deadline",
  "none",
  "forge-services policy: `Waits::within(left)`",
  [S+"types/running.rs:60 Running::served (copy)", "crates/forge-check/src/types.rs:28 RunTypes::verdicts (copy)"],
  ["none: both cap question and ping by the time left"],
  "one method on Waits; fields private",
  [S+"types/running.rs:60", "crates/forge-check/src/types.rs:28", "crates/forge-check/src/types.rs:16", "crates/forge-check/src/types.rs:22"])

m("timeout while a language loads",
  "TypesClient::loading_aware",
  "TypesClient::loading_aware",
  [S+"types/client.rs:224 loading_aware (owner)", S+"types/client.rs:186 types (inline copy)"],
  ["none: both re-ping and map Timeout to Loading when the language is loading"],
  "types() calls loading_aware on its call_while result",
  [S+"types/client.rs:224", S+"types/client.rs:175"])

m("whether a major version is in a range",
  "two: PackageVersion::holds and Majors::holds",
  "forge-packs Majors (PackageVersion holds a Majors)",
  ["crates/forge-packs/src/model/tool_serve.rs:253 Majors::holds", "crates/forge-packs/src/model/tool_serve.rs:35 PackageVersion::holds (copy)"],
  ["none: same min..=max test"],
  "PackageVersion { majors: Majors, .. }",
  ["crates/forge-packs/src/model/tool_serve.rs:18", "crates/forge-packs/src/model/tool_serve.rs:35", "crates/forge-packs/src/model/tool_serve.rs:244", "crates/forge-packs/src/model/tool_serve.rs:253"])

m("forge serve words of a server",
  "none: ServerName::serve_args and ServeTarget::parse are two enums",
  "forge-services: one `ServeTarget` (Types, Lsp, Mcp) with `words()` and `parse()`",
  [S+"server.rs:20 ServerName", S+"server.rs:43 ServerName::serve_args", S+"serve.rs:24 ServeTarget", S+"serve.rs:41 ServeTarget::parse (inverse)", S+"mcp/mod.rs:122 prepare (builds `serve lsp <id>` by hand)", A+"servers.rs:413 mcp_entry (`claude-forge serve mcp {server}` in a shell string)"],
  ["ServerName has no lsp variant, so mcp::prepare spells `serve lsp` itself",
   "mcp_entry names the binary `claude-forge` while every other site runs this Forge's executable (ctx.exe)"],
  "one enum; its words built only by `words()`; CI pattern check `\"serve\"` literal",
  [S+"server.rs:20", S+"server.rs:43", S+"serve.rs:24", S+"serve.rs:41"])

m("command line of an MCP server",
  "two: mcp::prepare (with Forge) and mcp_entry (without Forge)",
  "forge-services mcp: one function giving both command lines, placeholders through forge_core::template",
  [S+"mcp/mod.rs:86 prepare", A+"servers.rs:388 mcp_entry", S+"launch.rs:102 fill (copy of template::fill)", "crates/forge-core/src/template.rs:83 fill (owner of filling)", S+"mcp/mod.rs:23 PROJECT const vs servers.rs:408 \"{project}\" literal"],
  ["a start.args word other than {project} naming {root}: prepare fills it, mcp_entry writes `{root}` literally into .mcp.json",
   "mcp_entry fills without_forge words by chained str::replace: a value containing a later placeholder (`{package}` in a runtime value) is replaced again; template::fill does not",
   "the package/version/runtime values of a pin are recomputed in mcp_entry beside forge-tools package_vars"],
  "PROJECT and the fill private to forge-services mcp; app calls it",
  [S+"mcp/mod.rs:86", A+"servers.rs:388", S+"launch.rs:102", S+"mcp/mod.rs:23", S+"mcp/mod.rs:25", S+"mcp/mod.rs:27"])

m("a tool's MCP server section",
  "forge-services mcp::mcp_of",
  "forge-packs model: `Tool::mcp()` / `Tool::lsp()`",
  [S+"mcp/mod.rs:65 mcp_of (owner)", A+"servers.rs:265 mcp_holding (inline)", A+"hook/cache.rs:267 SessionPlan (inline)", A+"report/sources/machine.rs:183 servers (inline)", A+"servers.rs:200 relayed (serve.lsp inline)"],
  ["none: serve.as_ref()?.mcp.as_ref()"],
  "accessor on Tool in forge-packs; `serve` field private",
  [S+"mcp/mod.rs:65", S+"mcp/mod.rs:60"])

m("MCP servers a project has",
  "three answers",
  "forge-app ProjectServers::mcp_holding (active pack and a holding language), recorded in the plan the hooks and status read",
  [A+"servers.rs:258 mcp_holding (active tool and a holding language)", A+"hook/cache.rs:267 SessionPlan servers (every catalog tool with serve.mcp)", A+"report/sources/machine.rs:179 servers (tools the run's table resolved)"],
  ["serena's pack inactive and the person runs an MCP server of their own named `serena`: apply sets up no Forge server, yet PreToolUse classifies its calls by serena.yaml's serve.mcp.tools (refused tools denied with Forge's reason, reads/edits matched as file tools)",
   "a tool whose MCP server has no holding language: apply writes nothing, status lists it when the table resolved it (\"absent\")"],
  "one list computed in forge-app servers and stored in SessionPlan; CI pattern check `.mcp.as_ref()` only in the accessor",
  [A+"servers.rs:258", A+"hook/cache.rs:317", A+"report/sources/machine.rs:167"])

m("label of an MCP server",
  "serve.mcp.label (forge-services McpConfig.label)",
  "forge-packs McpServe.label",
  [S+"mcp/mod.rs:89 prepare (label = serve.mcp.label)", A+"report/sources/machine.rs:186 \"the {m} MCP server\" (copy)", S+"lifecycle.rs:234 Supervisor::label (dead)"],
  ["Serena: supervision notes say \"Serena stopped ...\", forge status names it \"the serena MCP server\""],
  "status reads McpServe.label",
  [A+"report/sources/machine.rs:186"])

m("a server's tools by kind",
  "two structures from serve.mcp.tools",
  "forge-packs McpTools (read/edit/refused/paths) referenced by forge-apply and the session plan",
  ["crates/forge-apply/src/desired/mod.rs:44 ServerTools", A+"hook/cache.rs:75 Server", A+"hook/cache.rs:101 ServerTool", A+"hook/cache.rs:188 SessionPlan::server_tool", A+"hook/cache.rs:317 server_of", A+"servers.rs:296 ServerTools built", A+"hook/cache.rs:66 Refusal"],
  ["the session plan's list carries refused and paths, ServerTools not; built from different server lists (see MCP servers a project has)"],
  "one model type, copied into neither",
  ["crates/forge-apply/src/desired/mod.rs:44", "crates/forge-apply/src/desired/mod.rs:55", A+"hook/cache.rs:75", A+"hook/cache.rs:101", A+"hook/cache.rs:188", A+"hook/cache.rs:66", A+"hook/cache.rs:178", A+"hook/decide/mod.rs:407", A+"hook/decide/mod.rs:416"])

m("MCP tool name of a server tool",
  "forge-app host (hooks.rs names, wire.rs server_tool)",
  "forge-app host module (INV7)",
  [A+"host/hooks.rs:95 names (compose)", A+"host/wire.rs:74 server_tool (parse)", "crates/forge-apply/src/desired/mod.rs:334 Builder::servers (`mcp__{name}`)", "crates/forge-guard/src/permission.rs:139 covers (parses `__`)"],
  ["agree today; forge-apply and forge-guard know Claude Code's naming outside host"],
  "host exposes `mcp_permission(server)` passed into forge-apply's inputs; guard receives parsed (server, tool)",
  ["crates/forge-apply/src/desired/mod.rs:325"])

m("supervision record of a server",
  "forge-services start::load_record/save_record",
  "forge-services start (every supervisor that outlives a step saves it, MCP proxy included)",
  [S+"start.rs:59 load_record (owner)", S+"start.rs:67 save_record", S+"start.rs:76 save_ended", S+"mcp/proxy.rs:207 run (Supervisor kept in memory only)", S+"types/service/mod.rs:214 Service::supervise (per-slot in memory, notes via ping)", S+"start.rs:197 Starter::status (reader)"],
  ["an MCP server that restarted or gave up during a session: forge status shows mcp-<server> `absent` with no notes (06.118 says from its record)",
   "an unreadable record reads as a never-started server"],
  "the proxy saves through save_record; load_record returns Result",
  [S+"start.rs:59", S+"start.rs:67", S+"start.rs:76", S+"mcp/proxy.rs:207", S+"start.rs:197", S+"start.rs:51"])

m("place of a server on disk",
  "split: forge-core Home (log, socket) and forge-services Place::of (lock, record, long-path address)",
  "forge-core Home (ARCHITECTURE: forge-core owns the cache and state paths)",
  [S+"server.rs:77 Place::of", "crates/forge-core/src/world/home.rs:212 Home::types_socket", "crates/forge-core/src/world/home.rs:274 Home::server_log", S+"socket.rs:22 address", "crates/forge-tests/src/state.rs:83 Project::types_socket (test)", "crates/forge-tests/tests/forge/s06_tools/servers.rs:138 type_sockets (test)", A+"pack/files.rs:67 case state cleared by TYPES_STEM prefix"],
  ["harness long-path fallback returns any forge-<16hex>.sock in TMPDIR; type_sockets any forge-*.sock; the product the hash of this repository's socket path",
   "pack test deletes the type service's state entries by the `types` stem prefix itself"],
  "Home::server_place(repo, stem) returning socket, log, lock, record; Place built only there; CI pattern check `.supervision.json` / `.starting`",
  [S+"server.rs:61", S+"server.rs:77", S+"server.rs:31", S+"server.rs:35", S+"socket.rs:31"])

m("start lock of a file",
  "forge-core release::lock_file (open) + services wait loop",
  "forge-core: one lock-file opener with a wait",
  [S+"lock.rs:19 StartLock::take", "crates/forge-core/src/release.rs:41 lock_file", "crates/forge-launcher/src/download.rs:87"],
  ["open-with-dir part identical; the wait loop is services' own"],
  "StartLock wraps the core lock; pub(crate)",
  [])

m("launch resolution of a server",
  "forge-tools LaunchContext + choose",
  "forge-tools LaunchContext (services passes it, no mirror struct)",
  ["crates/forge-tools/src/serve.rs:38 LaunchContext", "crates/forge-tools/src/serve.rs:90 choose (owner)", S+"launch.rs:15 Resolution (mirror)", S+"launch.rs:41 Resolution::choose (rebuilds LaunchContext)", S+"launch.rs:61 command_of", S+"mcp/mod.rs:98 prepare (command from resolved.argv by hand)"],
  ["none: field-for-field copy, except package_dir as a function"],
  "Resolution removed; command_of the one command builder",
  [])

m("first file matching a segment-glob path",
  "none",
  "forge-core glob: `first_match(dir, pattern, dialect)`",
  ["crates/forge-tools/src/serve.rs:67 first_match", A+"environments.rs:221 way_read", "crates/forge-tools/src/launch.rs:141 identities"],
  ["first_match matches with Hidden::Matched, the others with Dialect::FILES: a dotfile matched by `*` in one is skipped by the other"],
  "one function in forge-core glob",
  ["crates/forge-tools/src/serve.rs:67"])

m("installed version of a package",
  "forge-packs Installed::version (text), parsed differently by callers",
  "forge-packs Installed::version returning a Version (one parse policy)",
  [A+"servers.rs:365 installed (Version::coerce)", A+"wiring.rs:113 manifest_version (Version::parse, strict)", "crates/forge-packs/src/model/environment.rs:25 Installed::version", "crates/forge-model/src/plan.rs:922 dep_of (dependency fallback copy)"],
  ["Python dist `Version: 0.6.0.post1` (or npm `2.0`): servers::installed gives 0.6.0 (the type server picked by its major), wiring's manifest_version gives None (06.15 version unknown)"],
  "Installed::version -> Option<Version>; Version::coerce called only there",
  [A+"servers.rs:365"])

m("package directories an environment's probe gives",
  "none",
  "forge-app environments (or the environment record type): one `packages()` accessor",
  [A+"servers.rs:347 package_dir (`packages` value, else the env root)", A+"environments.rs:189 holds_project (`packages` value, else none)"],
  ["an environment record with no `packages` value: package_dir looks under the environment's root, holds_project finds no packages"],
  "a typed accessor on the environment record; the `\"packages\"` literal in one place",
  [A+"servers.rs:347"])

m("environment files of a unit as globs",
  "forge-app ProjectServers::environment_files",
  "forge-core relpath (unit-relative join) used by it",
  [A+"servers.rs:313 environment_files", "crates/forge-core/src/relpath.rs:84 join"],
  ["none: `_ if unit.is_empty()` arm gives the same as join"],
  "use relpath::join; drop the extra arm",
  [A+"servers.rs:313"])

m("how notes name the type service",
  "forge-services client::label()",
  "a const in forge-services; capitalisation at the edge",
  [S+"types/client.rs:252 label", A+"hook/runtime/types.rs:124 label_of (capitalised copy)", S+"types/service/host.rs:97 save_ended(label())"],
  ["none"],
  "pub const TYPE_SERVICE_LABEL",
  [A+"hook/runtime/types.rs:124"])

m("repository path of an absolute path (server code)",
  "forge-core relpath::relative_to / normalize_lexically",
  "forge-core relpath",
  ["crates/forge-core/src/relpath.rs:7 relative_to (owner)", "crates/forge-core/src/relpath.rs:50 normalize_lexically (owner)", "crates/forge-tools/src/served.rs:35 in_repo (normal + strip_prefix)", "crates/forge-tools/src/served.rs:138 normal (copy)", E+"python/types.rs:395 project_rel (canonicalize copy)", E+"typescript/types.rs:315 declared_in (inline canonicalize copy)"],
  ["\"../a\": served::normal gives \"a\" (pops nothing), normalize_lexically keeps \"../a\"",
   "project_rel / declared_in canonicalize (symlinks resolved), relative_to is lexical"],
  "clippy disallowed_methods `Path::strip_prefix` outside forge-core relpath for repository paths (or CI pattern)",
  ["crates/forge-tools/src/served.rs:138"])

m("syntax error offsets of a shown text",
  "python errors_of",
  "forge-ecosystems type_server: `TypeService::syntax_offsets(path, text)`",
  [E+"python/types.rs:324 errors_of", E+"python/types.rs:232 ask_types (inline)", E+"python/types.rs:261 probed (inline)", E+"typescript/types.rs:280 first_unbound (inline)"],
  ["none: syntax_errors()->index_of map"],
  "one method in the skeleton",
  [E+"python/types.rs:324"])

m("fresh binding name of a range",
  "none",
  "forge-ecosystems type_server: `bound_name(n)` and Overlay recording each name's span",
  [E+"python/types.rs:428 bind", E+"typescript/types.rs:232 wrapping", E+"typescript/types.rs:237 anchor (+2)", E+"python/types.rs:230 ask_types (open + 3)"],
  ["the wrappings differ by language by design; the `__forge_t{n}` text and the +3/+2 offsets coupled to them are re-typed"],
  "Overlay stores the name span; no offset literal",
  [E+"python/types.rs:428", E+"typescript/types.rs:232", E+"typescript/types.rs:237"])

m("identifier characters of a name",
  "none",
  "forge-ecosystems lsp (one identifier predicate per language, Unicode)",
  [E+"lsp.rs:264 is_word (ASCII)", E+"lsp.rs:294 last_word (ASCII)", E+"python/types.rs:436 last_name (Unicode)", E+"python/types.rs:459 word_at (via next_word, ASCII)", "crates/forge-extensions/src/support/text.rs:6 is_word"],
  ["Python `class Café:`: word_at names it `Caf`, so a spec `name: Café` never holds; last_name accepts `café.x` but declared()'s last_word stops at the ASCII boundary"],
  "one Unicode identifier predicate per language",
  [E+"python/types.rs:436", E+"python/types.rs:459"])

m("server failure of an unreadable file",
  "TypeService::sync",
  "TypeService::sync",
  [E+"type_server.rs:94 sync + :207 failed (owner)", E+"typescript/types.rs:171 TypeScript::check (reads and builds the failure inline, then sync reads again)"],
  ["none in text; the file is read twice"],
  "TS check uses sync's text",
  [E+"type_server.rs:207", E+"typescript/types.rs:165"])

m("text of a file read for a server",
  "none",
  "forge-core fs (one read-text policy: strict or lossy, named)",
  [E+"lsp.rs:254 read_text (lossy)", K+"lsp.rs:132 Lsp::sync (lossy)", K+"lsp.rs:238 Lsp::formatted (strict)", K+"files.rs:55 FileView::read_text (strict)", "crates/forge-check/src/change.rs:147 text (lossy)"],
  ["a file with one invalid UTF-8 byte: a diagnostics ask shows it lossily, a formatting ask of the same file fails with an io error"],
  "one reader in forge-core",
  [])

m("path of a file uri",
  "forge-core file_uri::path_of",
  "forge-core file_uri::path_of",
  ["crates/forge-core/src/file_uri.rs:19 path_of (owner)", E+"python/modules.rs:61 unescape (copy)"],
  ["\"file:///x%FF\": path_of gives byte 0xFF, unescape gives U+FFFD; unescape's from_str_radix accepts \"%+1\""],
  "modules.rs calls path_of",
  ["crates/forge-core/src/file_uri.rs:19"])

m("base texts of a change's files",
  "forge-check change (base copies)",
  "forge-check change: `Change::base_text(path)`",
  ["crates/forge-check/src/run/base.rs:208 overlay (strict UTF-8, unreadable dropped)", "crates/forge-check/src/change.rs:147 text (lossy)", "crates/forge-check/src/change.rs:184 base_copy"],
  ["a .py base copy holding a Latin-1 byte: overlay leaves it out (the server reads the edited file as the base, so the change's new diagnostic is dropped as at base); change::text reads it lossily"],
  "one base-text reader on Change",
  ["crates/forge-check/src/run/base.rs:208"])

m("files a typed where match reads",
  "forge-check pattern::run read",
  "forge-check exec (one read+is_binary helper)",
  ["crates/forge-check/src/exec/pattern.rs:173 (owner)", "crates/forge-check/src/exec/astgrep.rs:136 typed (copy)"],
  ["unreadable file: typed skips it silently"],
  "shared helper",
  ["crates/forge-check/src/exec/astgrep.rs:136"])

m("diagnostics beyond the base, one for one",
  "none: three multiset differences",
  "forge-core: one `multiset_added(base, now, key)` (or forge-check drop_seen made the shared one)",
  [S+"types/diag.rs:23 added", "crates/forge-check/src/exec/mod.rs:413 drop_seen", "crates/forge-extensions/src/python/whole.rs:40 counted"],
  ["none in the algorithm (count base keys, consume one per match)"],
  "one helper; added pub(crate)",
  [S+"types/diag.rs:23", S+"types/diag.rs:17"])

m("lines appended to a server log",
  "none",
  "forge-core (a log-appender with the private file mode)",
  [S+"server.rs:125 append / :143 Log::line", "crates/forge-core/src/world/debug.rs:9 log", A+"hook/runtime/effects.rs:25 append", "crates/forge-capabilities/src/log.rs:91"],
  ["log.rs sets FILE_MODE, the others create with the default mode"],
  "one appender in forge-core",
  [S+"server.rs:134", S+"server.rs:138", S+"server.rs:143"])

m("text of an MCP server's settings file",
  "forge-services mcp::settings_text (YAML edited as lines)",
  "forge-core yaml (section edit)",
  [S+"mcp/mod.rs:142 settings_text", S+"mcp/mod.rs:166 without_section", "crates/forge-core/src/yaml.rs:118"],
  ["settings_text treats any line starting with `key:` as the section, values written as JSON; a to_string error writes `null`"],
  "yaml section edit in forge-core",
  [S+"mcp/mod.rs:142", S+"mcp/mod.rs:180"])

m("waits of a server's clients",
  "forge-services policy WAITS / SUPERVISION",
  "forge-services policy (and the run Budgets for hook waits)",
  [S+"policy.rs:55 WAITS (owner)", S+"policy.rs:43 SUPERVISION", A+"hook/runtime/types.rs:30 HOOK_WAITS (300 ms, 2 s)", A+"pack/judge.rs:31 TYPES_LOADED_WAIT (180 s) + 500 ms poll", "crates/forge-tools/src/served.rs:19 ASK_LIMIT (60 s)", S+"types/service/connections.rs:258 200 ms", S+"types/client.rs:302 8192 buffer", "crates/forge-tests/src/serve.rs:17 START_SECS (test)"],
  ["served ask without a run timeout waits 60 s (ASK_LIMIT) while WAITS.question is 20 s and language_request 60 s"],
  "every number in the policy tables; CI pattern check `Duration::from_` outside policy.rs / budgets",
  [S+"policy.rs:8", S+"policy.rs:29", S+"policy.rs:43", S+"policy.rs:55", A+"hook/runtime/types.rs:30", A+"pack/judge.rs:31", "crates/forge-tools/src/served.rs:19"])

m("a type service's server as the service asks it",
  "two trait layers: forge-sdk TypeServer and forge-ecosystems Protocol",
  "forge-sdk TypeServer (one contract); Protocol folded into it or made private to the TypeService",
  [K+"types.rs:296 TypeServer", E+"lsp.rs:21 Protocol (describe/alive/stop/served/relay again)", E+"lsp.rs:60 Lsp wrapper (same name as forge_sdk::lsp::Lsp)", E+"type_server.rs:280-387 TypeService delegations"],
  ["none in behaviour: each method forwarded; default `served` refusals have two texts (\"{describe} answers no served operation\" vs \"this server answers no served operation\")"],
  "one trait",
  [K+"types.rs:296", E+"lsp.rs:21", E+"lsp.rs:60", E+"lsp.rs:68", K+"types.rs:313", E+"lsp.rs:43", E+"lsp.rs:53", K+"types.rs:326", E+"type_server.rs:280", E+"type_server.rs:284", E+"type_server.rs:288", E+"type_server.rs:375"])

m("child process of a server started",
  "forge-services child::Child::start",
  "forge-services child: `Spawn::of(command, cwd)` used by both",
  [S+"child.rs:115 Child::start (owner)", S+"rpc.rs:100 Connection::start (split_first/Invocation/cwd)", S+"mcp/proxy.rs:55 Proxy::spawn (same, plus home env)"],
  ["empty command: \"the server has no command\" vs \"{label} has no command\"; the proxy ignores create_dir_all of the home"],
  "one constructor",
  [S+"rpc.rs:100", S+"mcp/proxy.rs:55"])

m("TypeScript source and declaration extensions",
  "none (literals in Rust)",
  "pack data (the language's extensions in the typescript ecosystem file, INV4)",
  [E+"typescript/types.rs:46 preload (.ts .tsx .mts .cts, .d.*)", E+"typescript/types.rs:292 without_ext", "crates/forge-extensions/src/typescript/public_api.rs:21 SOURCE"],
  ["SOURCE has no .cjs, without_ext has it"],
  "extensions read from pack data",
  [E+"typescript/types.rs:46", E+"typescript/types.rs:292"])

m("module path without its extension",
  "none",
  "forge-ecosystems typescript (one stem function) used by forge-extensions through forge-sdk",
  [E+"typescript/types.rs:292 without_ext", "crates/forge-extensions/src/typescript/snapshot_stale.rs:102 stem", "crates/forge-extensions/src/typescript/public_api.rs:131 Js::resolve", "crates/forge-extensions/src/typescript/public_api.rs:207 sources_of"],
  ["`./impl.ts`: Js::resolve strips only .js/.jsx/.mjs/.cjs and resolves nothing; without_ext gives `./impl`"],
  "one function",
  [])

m("char boundary at or before an offset",
  "forge-ecosystems lsp::floor_char",
  "forge-core text utility (std str::floor_char_boundary once stable)",
  [E+"lsp.rs:237 floor_char", S+"types/service/docs.rs:91 (inline loop)", E+"typescript/tsserver.rs:122 (inline loop)", "crates/forge-extensions/src/typescript/public_api.rs:189"],
  ["none"],
  "one helper",
  [E+"lsp.rs:237"])

m("module an unresolved-import line names",
  "forge-packs ToolDiagnostics::unresolved",
  "forge-packs ToolDiagnostics::unresolved, handed to pack code as a typed matcher (not a pattern string)",
  ["crates/forge-packs/src/model/tool_diagnostics.rs:111 ToolDiagnostics::unresolved (owner)", E+"python/types.rs:86 Python::unimportable (copy)", E+"python/types.rs:23 start (recompiles the pattern with regex)"],
  ["the tool's `relative` is ignored by the copy", "a pattern with look-around (valid Pattern, invalid for regex): the copy silently turns 06.164 off — every question is asked as if the package were importable"],
  "ServerLaunch carries a compiled matcher; no regex::Regex::new in forge-ecosystems",
  [E+"python/types.rs:86", E+"python/types.rs:23", E+"python/types.rs:45"])

m("double-quoted string of a text for YAML",
  "forge-app forge_yaml",
  "forge-core yaml",
  [A+"forge_yaml.rs:39", A+"check.rs:427 quoted", A+"servers.rs:422 project_files quoted"],
  ["serialisation failure: servers gives `\"\"`, check.rs `''` (unreachable for &str)"],
  "one function",
  [A+"servers.rs:421"])
