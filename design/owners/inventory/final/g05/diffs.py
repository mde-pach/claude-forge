import re
SAME=re.compile(r"^\s*(identical|bytes agree today|agree today|same fields|same text|byte-for-byte identical|legitimately different steps|opening identical|identical rule|identical map|identical request|identical bodies|identical min|same meaning|clamping .* agrees|ServerName has no lsp variant|'\{project\}' spelled|type_tools dedup)",re.I)
OVR={
"ask_socket reads with START_SECS":{"input":"a type service slow to answer one request (between the policy answer wait and START_SECS)","answers":["crates/forge-services/src/socket.rs:105 (product): times out after its policy answer wait","crates/forge-tests/src/serve.rs ask_socket (harness): keeps waiting up to START_SECS, a start wait"]},
"UTF-8 position encoding":{"input":"a server that negotiated UTF-8 position encoding","answers":["crates/forge-services/src/types/service/docs.rs:83 offset: counts bytes","crates/forge-ecosystems/src/lsp.rs:213 index_of and crates/forge-sdk/src/lsp.rs:250 edited: count UTF-16 units (the SDK offers only utf-16, so unreachable today)"]},
"hidden files: first_match":{"input":"a launch candidate glob whose match is a hidden file (.bin/x)","answers":["crates/forge-tools/src/serve.rs:67 first_match (Hidden::Matched): found","forge-services launch::identities (Dialect::FILES): hidden excluded, not found"]},
"an MCP server: forge status names it":{"input":"an MCP server named in a note","answers":["forge status (report/sources/machine.rs): 'the serena MCP server'","its supervision and notes: serve.mcp.label"]},
"call_while keeps waiting":{"input":"a type-service answer slower than one wait slice while the service still works (`more()` true)","answers":["crates/forge-services/src/socket.rs call_while: keeps waiting slices","crates/forge-services/src/socket.rs:140 opened: returns Timeout on the first"]},
"opened drops its BufReader":{"input":"a server that writes more than one line in one read","answers":["crates/forge-services/src/socket.rs:140 opened: drops its BufReader, losing bytes past the first line","crates/forge-services/src/types/client.rs:278 relay: keeps the reader (frames follow)"]},
"forge-tests ask_socket uses START_SECS":{"input":"a slow answer on the socket","answers":["product: policy answer wait","crates/forge-tests ask_socket: START_SECS (a start wait) as the per-answer read timeout"]},
"serve switches a connection":{"input":"a connection that asks to become an LSP relay, or a held session's connection closing","answers":["crates/forge-services/src/types/service/connections.rs:145 serve: switches to the relay, unregisters the session on close","crates/forge-services/src/socket.rs:168 serve_lines: does neither (and has no caller)"]},
"proxy ignores the home directory":{"input":"the server's home directory cannot be created","answers":["crates/forge-services/src/mcp/proxy.rs:55 Proxy::spawn: error ignored, the spawn goes on","crates/forge-services/src/rpc.rs:100 Connection::start: failure mapped to an error"]},
"errors differ: Running":{"input":"a unit whose type service is not running","answers":["crates/forge-services/src/types/running.rs:28 Running: TypesError::NotRunning","crates/forge-app/src/hook/runtime/types.rs:42 hook: None, silently","crates/forge-app/src/types.rs:14 forge types: AppError::Other text","crates/forge-app/src/pack/judge.rs:86 judge: None"]},
"poll intervals:":{"input":"one poll of a wait loop","answers":["forge-services loops: waits.poll (20 ms)","hook: HOOK_WAITS.poll","crates/forge-app/src/pack/judge.rs:94: 500 ms literal","crates/forge-services/src/types/service/connections.rs:225: 200 ms literal","crates/forge-services/src/start.rs:163 Starter::spawn: Instant::now although Starter holds a Clock"]},
"Service::changed's environment branch":{"input":"a change to a type_environment file (pyproject.toml) of a prepared unit","answers":["crates/forge-services/src/types/service/host.rs:390 Host::changed: resets the servers","crates/forge-services/src/types/service/mod.rs:399 Service::changed: its environment branch never matches (instance() sets environment to Globs::default())"]},
"an LSP Info/Hint is dropped":{"input":"an LSP diagnostic of severity Info or Hint","answers":["crates/forge-ecosystems/src/lsp.rs (diagnostic): dropped before forge-services sees it","crates/forge-services/src/types/diag.rs:9 counts: its Info arm unreachable, so a change to counts has no effect"]},
"a rule asking only a served operation: plan":{"input":"a rule asking only a served operation","answers":["crates/forge-model/src/plan.rs:239 type_tools: counts its tool","type_project: gives no serve.types.tests project"]},
"type_project calls asks_types(true)":{"input":"a rule asking only a served operation, or with enforcements not in effect","answers":["crates/forge-model/src/plan.rs:232 asks_types: only enforcements in effect, served from the language","type_project: asks_types(true) on every enforcement and takes only the language's types tool, so no serve.types.tests project"]},
"hook asked: only typecheck runs":{"input":"a served-only tool (no serve.types.language) under a rule, after an edit","answers":["crates/forge-model/src/plan.rs:239 type_tools: includes it","forge-app hook (runtime/types.rs): asks Diagnostics by serve.types.language only, so its diagnostics are never asked"]},
"Starter::ensure steps the supervisor with SwitchedOff":{"input":"FORGE_SERVERS=off","answers":["crates/forge-services/src/start.rs:129 Starter::ensure: steps SwitchedOff and saves the record as Disabled","crates/forge-services/src/start.rs:198 Starter::status and crates/forge-services/src/serve.rs:90 serve(): answer disabled without touching the record","crates/forge-app/src/hook/runtime/types.rs:93 hook: returns None with no note"]},
"FORGE_SERVERS=off forge check, then":{"input":"FORGE_SERVERS=off forge check, then forge check with servers on","answers":["crates/forge-services/src/start.rs:119 ensure: loads State::Disabled and refuses","Starter::status (servers on): reports the record's 'disabled'"]},
"not-ready text 'not ready within":{"input":"the start wait passes","answers":["crates/forge-services/src/start.rs:189: 'not ready within N s; see LOG' as Failed's why","crates/forge-services/src/error.rs:46 ServiceError::NotReady: '<label> was not ready within N s; see LOG'"]},
"[T(language), U(served), T(served)]":None,
"bytes identical; proxy::send ignores":{"input":"Claude Code's stdout is gone while the proxy writes a line","answers":["crates/forge-services/src/mcp/proxy.rs:98 send: write error ignored, the proxy keeps running","crates/forge-services/src/rpc.rs:63 write_line: error mapped and returned"]},
"bytes agree today; nothing ties":None,
"header 'content-length: 5'":{"input":"a frame whose header is written 'content-length: 5' (lower case)","answers":["crates/forge-services/src/rpc.rs:23 read_body: reads it (case-insensitive)","crates/forge-tests/src/lsp.rs:44 (harness read): ignores it, body length 0"]},
"blank line before any header":{"input":"a blank line before any header","answers":["crates/forge-services/src/rpc.rs:23 read_body: skips it","crates/forge-tests/src/lsp.rs:44 (harness read): ends the headers and reads 0 bytes"]},
"non-JSON body: product gives":{"input":"a frame whose body is not JSON","answers":["crates/forge-services/src/rpc.rs:23 read_body: Value::Null","crates/forge-tests/src/lsp.rs:44 (harness read): None, the stream ends"]},
"position +1 and string-or-number":None,
"hooks' list comes from every catalog tool":{"input":"an MCP tool whose server holds no language in the project; or a refused tool","answers":["crates/forge-app/src/hook/cache.rs:75 (hooks): listed with its read/edit/refused kinds","crates/forge-apply/src/desired/mod.rs:44 ServerTools (apply): absent (built from mcp_holding); refused tools not represented"]},
"Python::check/ask_types/probed":{"input":"a type question that fails after Python::check (or ask_types, probed, errors_of, unimportable, diagnose) showed an overlay with server.show directly","answers":["crates/forge-ecosystems/src/type_server.rs:74 TypeService.texts: still the disk text, so the next sync() does not re-show the unchanged file","crates/forge-sdk/src/lsp.rs:103 Lsp.versions / the server: hold the overlay, so later answers are about the overlay"]},
"relay: a client message":{"input":"a client message with a method and \"id\": null","answers":["crates/forge-services/src/types/service/relay.rs:74: treated as a request and answered with id null","crates/forge-sdk/src/types.rs:509 JsonRpc::incoming: id null filtered, a notice"]},
"test client drops a server-to-client":{"input":"a server-to-client request (id and method)","answers":["crates/forge-tests/src/lsp.rs:79 (harness client): neither returned nor answered, the server waits","crates/forge-sdk/src/types.rs:509 JsonRpc::incoming: Incoming::Request, answered"]},
}
def split_colon(s):
    q=None
    for i,ch in enumerate(s):
        if ch in "'\"`" :
            q=None if q==ch else (ch if q is None else q)
        elif ch==':' and q is None and i+1<len(s) and s[i+1]==' ': return s[:i],s[i+2:]
    return None
def conv(d):
    d=str(d).strip()
    for k,v in OVR.items():
        if d.startswith(k): return v
    if SAME.match(d): return None
    sp=split_colon(d)
    if not sp: return {'input':d,'answers':[]}
    i,a=sp
    return {'input':i.strip(),'answers':[x.strip() for x in re.split(r';\s+',a) if x.strip()]}
