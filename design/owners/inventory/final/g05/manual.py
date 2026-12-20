import json
M={}
def m(k,**kw): M.setdefault(k,{}).update(kw)
def F(code,at,what,sev,ev='',others=(),inp='',gap='G2',src=()):
    return {'code':code,'at':at,'others':list(others),'what':what,'evidence':ev,'severity':sev,'input':inp,'verdict':'confirmed','gap':gap,'src':list(src)}
def addf(k,f): M.setdefault(k,{}).setdefault('findings',[]).append(f)
def drop(k,*srcs): M.setdefault(k,{}).setdefault('drop_findings',[]).extend(srcs)
# ---------- owner_should for multi records ----------
OS={
"Content-Length framed message":"forge_services::rpc",
"JSON line exchange on a Unix socket":"forge_services::socket",
"JSON-RPC error answer":"forge_sdk::types",
"LSP position":"forge_sdk::lsp",
"MCP servers set up in a project":"forge_app::servers",
"MCP tool name of a server tool":"forge_app::host",
"SDK diagnostic of a server diagnostic":"forge_sdk::types",
"a tool's MCP server section":"forge_packs::model::tool_serve",
"a tool's type-service language":"forge_packs::model::support",
"an MCP server's .mcp.json entry":"forge_services::mcp",
"declarations of a type and its supertypes":"forge_ecosystems::type_server",
"diagnostics a server gives for a served operation":"forge_sdk::lsp",
"diagnostics of a file from its server":"forge_sdk::lsp",
"failure of a request for a slot no server serves":"forge_services::types::service::host",
"files that restart a unit's servers":"forge_model::roles",
"first file matching a segment-glob path":"forge_core::glob",
"forge serve words of a server":"forge_services::serve",
"framed message written":"forge_services::rpc",
"health of a server on its socket":"forge_services::control",
"how notes name a server":"forge_services::server",
"how tools resolve for a server":"forge_tools::serve",
"identifier character of a type-service language":"forge_ecosystems::type_server",
"kind of a server's tool":"forge_packs::model::tool_serve",
"loading answer of a type question":"forge_services::types::client",
"one JSON-line call on a socket":"forge_services::socket",
"one value or a list":"forge_core (one one-or-many type, used by forge-packs wire and forge-sdk lsp)",
"place of a server on disk":"forge_core::world::home",
"server failure of an unreadable file":"forge_ecosystems::type_server",
"server start lock":"forge_core::release",
"server told a file changed on disk":"forge_sdk::lsp",
"service error of a lifecycle refusal":"forge_services::error",
"serving a connection's JSON-line requests":"forge_services::types::service::connections",
"start of a language's type server":"forge_sdk::lsp",
"starting a supervised child":"forge_services::child",
"starting the type service under its lifecycle":"forge_services::start",
"stopping the server on a socket":"forge_services::control",
"syntax error positions of a file":"forge_ecosystems::type_server",
"text of a file a server is shown":"forge_sdk::lsp",
"text of a server not ready in time":"forge_services::error",
"text with ranges wrapped":"forge_ecosystems::type_server",
"type-service client for a unit":"forge_services::types::running",
"waiting until a deadline":"forge_core::world::clock",
"what a changed file does to the type service's servers":"forge_services::types::service::host",
"what a server message is":"forge_sdk::types",
"whether a diagnostic counts":"forge_services::types::diag",
"whether a major version is in a range":"forge_packs::model::tool_serve",
"whether a path is a type server's watched file":"forge_packs::model::tool_serve",
"whether a rule needs the type service":"forge_model::plan",
"whether servers are switched off":"forge_services::lifecycle",
"writing one JSON line":"forge_services::rpc",
}
for k,v in OS.items(): m(k,owner_should=v)
# ---------- refuted / unsure multi claims ----------
m("server start lock",kinds={"crates/forge-launcher/src/download.rs:87":"delegate"})      # ver g05 M43 refuted: calls the owner
m("MCP tool name of a server tool",drop_impl=["crates/forge-guard/src/permission.rs:139"])  # ver g05 M58 refuted
# ---------- judged concepts (status '?' / no-owner) ----------
m("LSP connection a client is relayed to",status="multi-same",owner_now="crates/forge-sdk/src/types.rs:326",owner_should="forge_sdk::types",
  kinds={"crates/forge-sdk/src/types.rs:326":"owner","crates/forge-ecosystems/src/lsp.rs:53":"copy"},
  enforce="TypeServer::relay in forge-sdk is the only declaration; forge-ecosystems' Protocol trait drops its relay (TypeService implements TypeServer::relay from the Lsp it holds); CI: no `fn relay(&mut self) -> Option<&mut forge_sdk::lsp::Lsp>` outside crates/forge-sdk and the one impl")
m("LSP relay",status="single",owner_now="crates/forge-packs/src/model/tool_serve.rs:353",owner_should="forge_packs::model::tool_serve",
  kinds={"crates/forge-app/src/servers.rs:195":"delegate"},
  enforce="LspServe (serve.lsp) is the one declaration; ProjectServers::relayed only reads it; keep it pub(crate) in forge-app")
m("MCP pass-through of a session",status="single",owner_now="crates/forge-services/src/mcp/proxy.rs:207",owner_should="forge_services::mcp::proxy",
  enforce="proxy::run is the only entry (pub); everything else in mcp/proxy.rs stays private")
m("a file's diagnostics now and at base",status="single",owner_now="crates/forge-sdk/src/types.rs:275",owner_should="forge_sdk::types",
  kinds={"crates/forge-ecosystems/src/type_server.rs:349":"delegate"},
  enforce="FileDiagnostics is the SDK port's one answer type; TypeServer::diagnose implementations only fill it")
m("a language's server as the type service asks it",status="multi-differ",owner_now="crates/forge-sdk/src/types.rs:296",owner_should="forge_sdk::types",
  kinds={"crates/forge-sdk/src/types.rs:296":"owner","crates/forge-ecosystems/src/lsp.rs:21":"copy","crates/forge-ecosystems/src/type_server.rs:74":"glue","crates/forge-ecosystems/src/type_server.rs:88":"glue"},
  differences=[{"input":"a served operation asked of a server that answers none",
                "answers":["crates/forge-sdk/src/types.rs:313 (TypeServer::served default): `this server answers no served operation`",
                           "crates/forge-ecosystems/src/lsp.rs:46 (Protocol::served default, reached through TypeService): `<name version> answers no served operation`"]}],
  enforce="one trait: forge-ecosystems' Protocol keeps only what TypeServer lacks (show, is_open, syntax_errors, locations) and stops redeclaring describe/alive/stop/served/relay; the refusal text is one ServerError constructor in forge-sdk")
addf("a language's server as the type service asks it",F("DUP","crates/forge-ecosystems/src/lsp.rs:21","Two traits declare the same lifecycle methods (describe, alive, stop, served, relay) for the same server, one forwarding to the other, each with its own default refusal of a served operation worded differently.","smell",
  ev="types.rs:313-315 `Err(ServerError::Failed(\"this server answers no served operation\".to_owned()))`; lsp.rs:46-48 `Err(ServerError::Failed(format!(\"{} answers no served operation\", self.describe())))`",
  others=["crates/forge-sdk/src/types.rs:296","crates/forge-ecosystems/src/type_server.rs:280"],gap="G1",src=["conv/fresh-r2:8"]))
m("a language-server connection",status="single",owner_now="crates/forge-sdk/src/types.rs:532",owner_should="forge_sdk::types",
  kinds={"crates/forge-services/src/rpc.rs:87":"delegate","crates/forge-services/src/rpc.rs:1":"delegate"},
  enforce="LanguageConnection (forge-sdk port) is the one contract; forge-services rpc::Connection is its only implementation and stays pub(crate) behind LanguageClients")
m("a started language server with shown documents",status="single",owner_now="crates/forge-sdk/src/lsp.rs:20",owner_should="forge_sdk::lsp",
  kinds={"crates/forge-ecosystems/src/typescript/tsserver.rs:43":"local"},
  enforce="per protocol one type: forge-sdk Lsp for LSP servers, TsServer for tsserver only (different wire); neither redeclares the other's records (see 'text of a file a server is shown')")
m("a unit as the host prepared it",status="single",owner_now="crates/forge-services/src/types/service/connections.rs:61",owner_should="forge_services::types::service::connections",
  kinds={"crates/forge-services/src/types/service/host.rs:261":"delegate"},
  enforce="UnitView (connections.rs) is what the host publishes; Host::config only reads its own prepared map; both pub(super)")
m("a unit's type service configuration",status="single",owner_now="crates/forge-services/src/types/config.rs:235",owner_should="forge_services::types::config",
  kinds={"crates/forge-services/src/types/config.rs:65":"owner","crates/forge-app/src/servers.rs:158":"delegate","crates/forge-app/src/servers.rs:71":"delegate","crates/forge-services/src/serve.rs:56":"glue","crates/forge-services/src/types/config.rs:1":"owner"},
  enforce="config::prepare is the only constructor of TypesConfig (make its fields pub(crate) and give it no public literal constructor); forge-app only gathers TypesInput")
m("an instance's view of its server",status="single",owner_now="crates/forge-services/src/types/service/connections.rs:37",owner_should="forge_services::types::service::connections",
  kinds={"crates/forge-services/src/types/service/connections.rs:50":"owner","crates/forge-services/src/types/service/mod.rs:172":"delegate"},
  enforce="View is written only by Service::publish and read only by Shared::status; both pub(super)")
m("byte offset of an LSP position",status="multi-differ",owner_now="none",owner_should="forge_sdk::lsp",
  differences=[{"input":"an LSP position object without `line` or `character`","answers":["crates/forge-services/src/types/service/docs.rs:83 offset: reads 0 for the missing field (an edit lands at the line start)","crates/forge-ecosystems/src/lsp.rs:213 index_of: never reached, Pos::from_json returns None and the location is skipped","crates/forge-sdk/src/lsp.rs:250 edited: returns None for the whole edit list"]},
               {"input":"a server that negotiated UTF-8 position encoding","answers":["crates/forge-services/src/types/service/docs.rs:83: counts bytes","crates/forge-ecosystems/src/lsp.rs:213: always counts UTF-16 units"]}],
  enforce="one Position type in forge-sdk lsp with offset_in(text, encoding) and of_offset; docs::offset, lsp::index_of and edited's closure call it; CI pattern: no `len_utf16()` outside crates/forge-sdk/src/lsp.rs")
m("choosing a launch candidate",status="single",owner_now="crates/forge-tools/src/serve.rs:90",owner_should="forge_tools::serve",
  kinds={"crates/forge-services/src/launch.rs:1":"delegate","crates/forge-tools/src/serve.rs:18":"owner"},
  enforce="serve::choose is the one decision; forge-services launch only renders its Launchable into a command line")
m("client waits table",status="single",owner_now="crates/forge-services/src/policy.rs:29",owner_should="forge_services::policy",
  kinds={"crates/forge-app/src/hook/runtime/types.rs:30":"local","crates/forge-services/src/policy.rs:55":"owner"},
  enforce="Waits values only in forge-services policy.rs (the hook's short waits become a named row there, HOOK_WAITS); CI pattern: no `Waits {` literal outside policy.rs")
m("control answer envelope",status="multi-same",owner_now="crates/forge-services/src/types/mod.rs:153",owner_should="forge_services::control",
  kinds={"crates/forge-services/src/control.rs:36":"copy"},
  differences=[],enforce="one answer envelope (status, error) in control.rs that types::Response embeds; no second Deserialize struct of the ping answer")
m("declaration a definition names",status="single",owner_now="crates/forge-ecosystems/src/type_server.rs:31",owner_should="forge_ecosystems::type_server",
  kinds={"crates/forge-ecosystems/src/python/types.rs:60":"delegate","crates/forge-ecosystems/src/typescript/types.rs:152":"delegate"},
  enforce="Language::decl is the one seam; each language implements it once")
m("declaration location as a server answers it",status="single",owner_now="crates/forge-ecosystems/src/lsp.rs:195",owner_should="forge_ecosystems::lsp",
  kinds={"crates/forge-ecosystems/src/lsp.rs:17":"glue","crates/forge-ecosystems/src/typescript/tsserver.rs:61":"local"},
  enforce="Loc (lsp.rs) is the one location type; ts_loc converts tsserver's span into it (protocol-specific input); keep both pub(crate)")
m("declaration locations a server gives at a position",status="single",owner_now="crates/forge-ecosystems/src/lsp.rs:150",owner_should="forge_ecosystems::lsp",
  kinds={"crates/forge-ecosystems/src/typescript/tsserver.rs:181":"local"},
  enforce="Protocol::locations is the seam; one implementation per wire (LSP, tsserver)")
m("diagnostics a change added",status="multi-same",owner_now="crates/forge-services/src/types/diag.rs:23",owner_should="forge_core (one multiset difference of findings now against base)",
  kinds={"crates/forge-services/src/types/diag.rs:23":"owner"},
  enforce="one count-then-consume difference (now less base) in a lower crate, used by forge-services diag::added, forge-check drop_seen and the python whole extension")
m("did-not-start text of a language server",status="multi-differ",owner_now="crates/forge-services/src/error.rs:25",owner_should="forge_services::error",
  kinds={"crates/forge-services/src/error.rs:25":"owner","crates/forge-sdk/src/types.rs:292":"local"},
  add_impl={"crates/forge-services/src/types/service/mod.rs:199":"copy","crates/forge-services/src/types/service/mod.rs:275":"copy","crates/forge-sdk/src/lsp.rs:52":"copy","crates/forge-ecosystems/src/typescript/tsserver.rs:69":"copy"},
  differences=[{"input":"ty's process cannot be spawned (a type service slot)","answers":["crates/forge-sdk/src/lsp.rs:52: `ty did not start: <io error>`","crates/forge-services/src/types/service/mod.rs:199: `<label> did not start: ty did not start: <io error>` (prefix doubled)","crates/forge-services/src/error.rs:25 ServiceError::Failed: `<label> did not start: <why>` (typed, but not used by Service::server)"]}],
  enforce="the did-not-start failure stays typed (ServiceError::Failed { label, why: ServerError }) from Lsp::start to the edge; Service::server returns the typed error; CI pattern: `did not start` literal only in crates/forge-services/src/error.rs")
addf("did-not-start text of a language server",F("DUP","crates/forge-services/src/types/service/mod.rs:199","Service::server re-types ServiceError::Failed's text as a String and wraps a reason that already carries the SDK's own `did not start` prefix, so the person reads the prefix twice.","defect",
  ev="service/mod.rs:198-205 `return Err(format!(\"{label} did not start: {why}\"))`; sdk lsp.rs:52 `ServerError::Failed(format!(\"{name} did not start: {e}\"))`",
  others=["crates/forge-services/src/error.rs:25","crates/forge-sdk/src/lsp.rs:52","crates/forge-ecosystems/src/typescript/tsserver.rs:69","crates/forge-services/src/types/service/mod.rs:275"],
  inp="ty's process cannot be spawned: Lsp::start fails with `ty did not start: <io error>`, start() stores it as the supervisor's why, and server() answers `<label> did not start: ty did not start: <io error>`",gap="G1",src=["conv/fresh-r2:10"]))
m("fingerprint of a server configuration",status="single",owner_now="crates/forge-services/src/server.rs:104",owner_should="forge_services::server",
  kinds={"crates/forge-services/src/server.rs:100":"owner","crates/forge-services/src/types/service/host.rs:46":"delegate"},
  enforce="Fingerprint::of is the only constructor (tuple field private); it hashes through forge-core hash (Sha256Hex) instead of its own sha2 use")
m("how a language server is launched",status="multi-same",owner_now="crates/forge-sdk/src/types.rs:389",owner_should="forge_sdk::types",
  kinds={"crates/forge-sdk/src/types.rs:389":"owner","crates/forge-services/src/types/config.rs:25":"copy"},
  add_impl={"crates/forge-services/src/types/service/mod.rs:249":"glue"},
  enforce="TypesConfig holds a ServerLaunch per slot (minus nothing) instead of Launched; the folder lives once (Language.folder) and ServerLaunch is built from it, no field-by-field copy")
addf("how a language server is launched",F("DUP","crates/forge-services/src/types/config.rs:25","Launched is ServerLaunch minus root/folder/unit/log/files, copied field by field at start; the folder a server opens is held in three structs (Language.folder, TypesConfig.folder, TypesInput.folder) and Service::start reads TypesConfig.folder, right only because instance() copies language.folder into it.","smell",
  ev="config.rs:25-36 Launched fields; service/mod.rs:249-260 `ServerLaunch { root: .., folder: self.config.root.join(&self.config.folder), command: launched.command, server: launched.server, settings: launched.settings, .. }`; config.rs:291 `folder: language.folder.clone()`",
  others=["crates/forge-sdk/src/types.rs:389","crates/forge-services/src/types/service/mod.rs:249","crates/forge-services/src/types/config.rs:58"],gap="G1",src=["conv/fresh-r2:7"]))
m("how a server's messages are framed",status="single",owner_now="crates/forge-sdk/src/types.rs:449",owner_should="forge_sdk::types",
  kinds={"crates/forge-sdk/src/types.rs:451":"owner","crates/forge-sdk/src/types.rs:464":"local","crates/forge-ecosystems/src/typescript/tsserver.rs:18":"local","crates/forge-ecosystems/src/typescript/tsserver.rs:21":"local","crates/forge-services/src/child.rs:26":"copy"},
  enforce="Wire (forge-sdk) says the framing with a typed Framing enum that forge-services' child reuses instead of mapping Wire::lines()'s bool to its own Framing")
m("id a server line answers",status="multi-differ",owner_now="crates/forge-sdk/src/types.rs:509",owner_should="forge_sdk::types",
  add_impl={"crates/forge-sdk/src/types.rs:509":"owner"},
  differences=[{"input":"server line {\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{..}}","answers":["crates/forge-services/src/mcp/proxy.rs:125 answer_id: Some(Null), counted as an answer","crates/forge-sdk/src/types.rs:509 JsonRpc::incoming: id null filtered, Other"]}],
  enforce="the MCP proxy classifies lines with JsonRpc::incoming; answer_id removed")
m("inlay hints of a range",status="single",owner_now="crates/forge-ecosystems/src/typescript/tsserver.rs:188",owner_should="forge_ecosystems::typescript",
  kinds={"crates/forge-ecosystems/src/typescript/types.rs:74":"glue","crates/forge-ecosystems/src/typescript/types.rs:84":"delegate"},
  enforce="TsProtocol::hints is the one ask; typescript only")
m("major condition on an installed package",status="multi-same",owner_now="crates/forge-packs/src/model/tool_serve.rs:253",owner_should="forge_packs::model::tool_serve",
  add_impl={"crates/forge-packs/src/model/tool_serve.rs:253":"owner"},kinds={"crates/forge-packs/src/model/tool_serve.rs:18":"local"},
  enforce="PackageVersion holds a Majors and calls Majors::holds; no second min..=max test")
m("module separator of a language",status="single",owner_now="crates/forge-sdk/src/types.rs:316",owner_should="forge_sdk::types",
  add_impl={"crates/forge-sdk/src/types.rs:316":"owner"},kinds={"crates/forge-sdk/src/lsp.rs:332":"delegate","crates/forge-ecosystems/src/type_server.rs:379":"glue"},
  enforce="TypeServer::module_separator is the one seam; the language's SEPARATOR const answers it")
m("name and version of a server",status="single",owner_now="crates/forge-sdk/src/types.rs:298",owner_should="forge_sdk::types",
  kinds={"crates/forge-sdk/src/lsp.rs:81":"local"},
  enforce="TypeServer::describe is the seam; the entry's short name rule lives once in forge-sdk (see 'start of a language's type server')")
m("note of a supervisor's runtime",status="single",owner_now="crates/forge-services/src/lifecycle.rs:110",owner_should="forge_services::lifecycle",
  add_impl={"crates/forge-services/src/lifecycle.rs:110":"owner"},
  enforce="Runtime::note is the seam; each runtime only stores the note")
m("now since the epoch",status="single",owner_now="crates/forge-core/src/world/clock.rs:18",owner_should="forge_core::world::clock",
  add_impl={"crates/forge-core/src/world/clock.rs:18":"owner"},
  enforce="Clock::since_epoch is the only reading; clippy disallowed-methods on SystemTime::now outside forge-core")
m("package and module of a declaration file",status="single",owner_now="crates/forge-ecosystems/src/type_server.rs:20",owner_should="forge_ecosystems::type_server",
  add_impl={"crates/forge-ecosystems/src/type_server.rs:20":"owner"},kinds={"crates/forge-ecosystems/src/python/types.rs:347":"delegate","crates/forge-ecosystems/src/typescript/types.rs:312":"delegate"},
  enforce="each Language answers it once for its own layout (site-packages, node_modules); no shared copy")
m("pending answer of a server request",status="single",owner_now="crates/forge-sdk/src/types.rs:414",owner_should="forge_sdk::types",
  kinds={"crates/forge-ecosystems/src/lsp.rs:14":"local"},
  enforce="Pending is the one owed answer; Later<T> is a typed view built from it")
m("ranges of deprecated diagnostics",status="single",owner_now="crates/forge-ecosystems/src/typescript/tsserver.rs:208",owner_should="forge_ecosystems::typescript",
  kinds={"crates/forge-ecosystems/src/typescript/types.rs:113":"delegate"},
  enforce="typescript only; TsProtocol::deprecated is the one ask")
m("ranges whose overlay breaks the syntax",status="single",owner_now="crates/forge-ecosystems/src/type_server.rs:20",owner_should="forge_ecosystems::type_server",
  add_impl={"crates/forge-ecosystems/src/type_server.rs:20":"owner"},
  enforce="each language computes it from its own syntax errors (python errors_of, typescript); see 'syntax error positions of a file' for the shared part")
m("refusal of a server's tools",status="multi-same",owner_now="crates/forge-packs/src/model/tool_serve.rs:543",owner_should="forge_packs::model::tool_serve",
  enforce="the session plan cache stores the model's Refused (derive Serialize there) instead of its own Refusal")
addf("refusal of a server's tools",F("DUP","crates/forge-app/src/hook/cache.rs:66","The hooks' session-plan cache declares Refusal {tools, says} field for field like the model's Refused, only to add Serialize; nothing keeps the two equal.","drift",
  ev="cache.rs:66 `pub(crate) struct Refusal { pub tools: Vec<String>, pub says: String }`; tool_serve.rs:543 `pub struct Refused { pub tools: Vec<String>, pub says: String }`",
  others=["crates/forge-packs/src/model/tool_serve.rs:543"],gap="G3"))
m("relayed client hearing notifications",status="multi-same",owner_now="crates/forge-sdk/src/types.rs:501",owner_should="forge_sdk::types",
  add_impl={"crates/forge-sdk/src/types.rs:501":"owner"},
  enforce="the relay builds the notification with JsonRpc::message(.., awaited: false); no `\"jsonrpc\": \"2.0\"` literal outside crates/forge-sdk/src/types.rs")
m("relaying an LSP client to a slot's server",status="single",owner_now="crates/forge-services/src/types/service/relay.rs:36",owner_should="forge_services::types::service::relay",
  kinds={"crates/forge-services/src/types/service/connections.rs:184":"delegate","crates/forge-services/src/types/service/relay.rs:1":"owner"},
  enforce="relay.rs is the only module that touches a relayed client; connections only hands it the stream")
m("relaying stdio to the type service",status="multi-differ",owner_now="crates/forge-services/src/socket.rs:140",owner_should="forge_services::socket",
  add_impl={"crates/forge-services/src/socket.rs:140":"owner"},
  differences=[{"input":"a type service that accepts the connection but never answers","answers":["crates/forge-services/src/socket.rs:140 opened: read/write timeouts, the call fails with Timeout","crates/forge-services/src/types/client.rs:278 relay: no timeout, the LSP client's process blocks forever"]}],
  enforce="client::relay opens its connection through socket::opened (one connect/timeout/write/read)")
m("request to a language server",status="single",owner_now="crates/forge-sdk/src/types.rs:538",owner_should="forge_sdk::types",
  kinds={"crates/forge-services/src/rpc.rs:187":"delegate","crates/forge-services/src/rpc.rs:164":"local","crates/forge-ecosystems/src/typescript/tsserver.rs:82":"local"},
  enforce="LanguageConnection::request is the port; rpc::Connection implements it once; the test client (forge-tests lsp.rs) is the harness's own black-box client")
m("server as the hooks see it",status="multi-differ",owner_now="crates/forge-apply/src/desired/mod.rs:44",owner_should="forge_packs::model::tool_serve",
  add_impl={"crates/forge-apply/src/desired/mod.rs:44":"owner"},
  differences=[{"input":"an MCP tool whose server holds no language in the project","answers":["crates/forge-app/src/hook/cache.rs:75 Server: listed (built from every catalog tool), its read/edit/refused known to the hooks","crates/forge-apply/src/desired/mod.rs:44 ServerTools: absent (built from mcp_holding)"]},
               {"input":"a refused tool","answers":["crates/forge-app/src/hook/cache.rs:75: kept in refused","crates/forge-apply/src/desired/mod.rs:44: not represented"]}],
  enforce="one projection of serve.mcp.tools (McpTools::kind_of) in forge-packs; apply and hooks consume it")
m("server failure",status="single",owner_now="crates/forge-sdk/src/types.rs:286",owner_should="forge_sdk::types",
  kinds={"crates/forge-app/src/exit.rs:93":"glue"},
  enforce="ServerError is the one failure of a language server; AppError::Service wraps forge-services' ServiceError, a different failure")
m("server log of a repository",status="single",owner_now="crates/forge-services/src/server.rs:134",owner_should="forge_services::server",
  kinds={"crates/forge-core/src/world/home.rs:274":"delegate"},
  enforce="Home::server_log decides the path, Log writes lines; Log::open the only opener")
m("spawning a server for its supervisor",status="single",owner_now="crates/forge-services/src/lifecycle.rs:112",owner_should="forge_services::lifecycle",
  kinds={"crates/forge-services/src/mcp/proxy.rs:55":"delegate"},
  enforce="Runtime::spawn is the seam; each runtime spawns through child::Child::start (see 'starting a supervised child')")
m("start of a type question",status="single",owner_now="crates/forge-sdk/src/types.rs:306",owner_should="forge_sdk::types",
  kinds={"crates/forge-sdk/src/types.rs:306":"owner"},
  enforce="TypeServer::asking is the seam; Language::asking only clears per-question caches")
m("starting a language-server connection",status="single",owner_now="crates/forge-sdk/src/types.rs:552",owner_should="forge_sdk::types",
  kinds={"crates/forge-sdk/src/types.rs:554":"owner","crates/forge-services/src/rpc.rs:100":"delegate","crates/forge-services/src/rpc.rs:211":"delegate"},
  enforce="LanguageClients::start is the port; forge-services rpc implements it once")
m("state-file error of a path",status="multi-same",owner_now="none",owner_should="forge_core::fs",
  differences=[],enforce="one typed io-at-a-path error in forge-core (path + io::Error source) that HookError and ServiceError wrap with #[from]; ServiceError::State keeps the io::Error instead of to_string()")
m("stopping a language server",status="single",owner_now="crates/forge-sdk/src/types.rs:302",owner_should="forge_sdk::types",
  kinds={"crates/forge-sdk/src/types.rs:536":"owner","crates/forge-sdk/src/lsp.rs:94":"delegate"},
  enforce="TypeServer::stop / LanguageConnection::stop are the seams; one implementation per wire")
m("text of a server not ready in time",status="multi-differ",owner_now="crates/forge-services/src/error.rs:46",owner_should="forge_services::error",
  kinds={"crates/forge-services/src/error.rs:46":"owner","crates/forge-services/src/start.rs:189":"copy"},
  differences=[{"input":"the type service passes no ready check within the start wait (60 s)","answers":["crates/forge-services/src/start.rs:189 via State::Failed -> ServiceError::Failed: `<label> did not start: not ready within 60 s; see <log>`","crates/forge-services/src/error.rs:46 ServiceError::NotReady (state still Absent/Starting): `<label> was not ready within 60 s; see <log>`"]}],
  enforce="Starter::spawn returns a typed StartFailed(NotReady{secs, log}) rendered only by ServiceError's Display")
m("the repository's running type service",status="single",owner_now="crates/forge-services/src/types/running.rs:18",owner_should="forge_services::types::running",
  kinds={"crates/forge-sdk/src/types.rs:369":"owner","crates/forge-services/src/types/service/host.rs:107":"local","crates/forge-services/src/types/service/host.rs:122":"local","crates/forge-services/src/types/service/host.rs:53":"local","crates/forge-services/src/types/service/host.rs:1":"local","crates/forge-services/src/types/service/mod.rs:1":"local","crates/forge-services/src/types/mod.rs:1":"local","crates/forge-services/src/types/running.rs:1":"owner"},
  enforce="Running is the one implementation of the forge-sdk Servers port tool runs reach; Host is the server side; Running::new the only constructor")
m("type definitions of expressions",status="single",owner_now="crates/forge-ecosystems/src/type_server.rs:20",owner_should="forge_ecosystems::type_server",
  add_impl={"crates/forge-ecosystems/src/type_server.rs:20":"owner"},kinds={"crates/forge-ecosystems/src/python/types.rs:118":"delegate","crates/forge-ecosystems/src/typescript/types.rs:165":"delegate"},
  enforce="each language answers it once behind the Language seam; the unreadable-file failure goes through type_server::failed (see 'server failure of an unreadable file')")
m("type service status",status="single",owner_now="crates/forge-services/src/types/mod.rs:126",owner_should="forge_services::types",
  kinds={"crates/forge-services/src/types/service/connections.rs:90":"delegate","crates/forge-services/src/types/client.rs:144":"copy"},
  enforce="Status embeds control::Health; TypesClient::ping goes through control::ping (see 'health of a server on its socket')")
m("type service test project",status="single",owner_now="crates/forge-packs/src/model/tool_serve.rs:322",owner_should="forge_packs::model::tool_serve",
  kinds={"crates/forge-packs/src/model/tool_serve.rs:337":"owner","crates/forge-app/src/pack/project.rs:123":"delegate"},
  enforce="the declaration is in the tool file model; forge-app pack/project.rs only materialises it")
m("type verdicts of matches",status="single",owner_now="crates/forge-ecosystems/src/type_server.rs:306",owner_should="forge_ecosystems::type_server",
  kinds={"crates/forge-check/src/types.rs:28":"delegate","crates/forge-services/src/types/client.rs:175":"delegate","crates/forge-services/src/types/service/mod.rs:461":"delegate"},
  enforce="TypeServer::find answers; the socket layers (client, service) only carry the question")
m("type-service code entry",status="single",owner_now="crates/forge-sdk/src/types.rs:558",owner_should="forge_sdk::types",
  kinds={"crates/forge-sdk/src/types.rs:562":"owner","crates/forge-ecosystems/src/python/types.rs:21":"delegate","crates/forge-ecosystems/src/typescript/types.rs:24":"delegate"},
  enforce="TypeServiceCode (StartFn) is the registry entry; each language registers one")
m("waiting until a deadline",status="multi-differ",owner_now="none")
m("what a language adds to the type server skeleton",status="single",owner_now="crates/forge-ecosystems/src/type_server.rs:20",owner_should="forge_ecosystems::type_server",
  kinds={"crates/forge-ecosystems/src/python/types.rs:45":"delegate","crates/forge-ecosystems/src/typescript/types.rs:142":"delegate"},
  enforce="Language trait (pub(crate)) is the only seam")
m("what an MCP server runs with",status="single",owner_now="crates/forge-services/src/mcp/mod.rs:86",owner_should="forge_services::mcp",
  kinds={"crates/forge-services/src/mcp/mod.rs:31":"owner","crates/forge-app/src/servers.rs:212":"delegate","crates/forge-app/src/servers.rs:86":"delegate","crates/forge-services/src/serve.rs:58":"glue"},
  enforce="mcp::prepare is the only constructor of McpConfig; forge-app only gathers its input")
m("what the type service is told",status="single",owner_now="crates/forge-app/src/hook/runtime/types.rs:52",owner_should="forge_app::hook::runtime::types",
  kinds={"crates/forge-app/src/hook/decide/mod.rs:289":"delegate","crates/forge-app/src/hook/runtime/types.rs:1":"owner"},
  enforce="TypesEffect is decided in decide/ and performed only in runtime::types::tell")
m("whether a file can see a package's types",status="single",owner_now="crates/forge-ecosystems/src/type_server.rs:37",owner_should="forge_ecosystems::type_server",
  kinds={"crates/forge-ecosystems/src/type_server.rs:37":"owner","crates/forge-ecosystems/src/python/reach.rs:65":"local","crates/forge-ecosystems/src/python/reach.rs:83":"local"},
  enforce="Language::reaches is the seam (default: unsure is yes); python's reach module answers it once")
m("whether a path is a type server's watched file",status="multi-differ")
m("whether a position is deprecated",status="single",owner_now="crates/forge-ecosystems/src/typescript/tsserver.rs:217",owner_should="forge_ecosystems::typescript",
  kinds={"crates/forge-ecosystems/src/typescript/types.rs:125":"delegate"},enforce="typescript only")
m("whether the server ended within a wait",status="single",owner_now="crates/forge-tests/src/serve.rs:49",owner_should="forge_tests::serve",enforce="harness helper; the one wait for a served process in tests")
m("process of a served command",status="single",owner_now="crates/forge-tests/src/serve.rs:44",owner_should="forge_tests::serve",enforce="harness helper")
m("whether the type service is stopping",status="multi-same",owner_now="crates/forge-services/src/control.rs:54",owner_should="forge_services::control",
  add_impl={"crates/forge-services/src/control.rs:54":"owner"},
  enforce="TypesClient::stop calls control::stop; wait_gone stays private to control")
m("why a socket call gave no answer",status="multi-differ",owner_now="crates/forge-services/src/error.rs:102",owner_should="forge_services::error",
  differences=[{"input":"the type service closes the connection without answering","answers":["crates/forge-services/src/error.rs:111 CallError::Closed: `the server closed the connection`","crates/forge-services/src/types/client.rs:64 TypesError: no Closed variant, becomes Failed(text)"]}],
  enforce="TypesError wraps CallError (#[from]) instead of restating NotRunning/Timeout/Unreadable")
m("wire message of a request or notification",status="single",owner_now="crates/forge-sdk/src/types.rs:449",owner_should="forge_sdk::types",
  add_impl={"crates/forge-sdk/src/types.rs:449":"owner"},kinds={"crates/forge-sdk/src/types.rs:501":"delegate","crates/forge-ecosystems/src/typescript/tsserver.rs:25":"local"},
  enforce="Wire::message is the seam; one implementation per wire")
m("notification sent to a language server",status="single",owner_now="crates/forge-services/src/rpc.rs:198",owner_should="forge_services::rpc",
  kinds={"crates/forge-services/src/rpc.rs:198":"owner"},enforce="LanguageConnection::notify implemented once (rpc::Connection); the harness client is a test copy")
m("rendering of a server start refusal",status="multi-differ",owner_now="crates/forge-services/src/error.rs:87",owner_should="forge_services::error",
  add_impl={"crates/forge-services/src/error.rs:87":"owner","crates/forge-services/src/types/service/mod.rs:199":"copy","crates/forge-services/src/types/service/mod.rs:234":"copy"},
  differences=[{"input":"a type server that exited too often (Refusal::GaveUp)","answers":["crates/forge-services/src/types/service/mod.rs:234 (type service): '<label> did not start: <why>'","crates/forge-services/src/error.rs:87 ServiceError::refused (forge serve): '<label> stopped too often and is not started again: <why>'"]},
               {"input":"FORGE_SERVERS=off (Refusal::Disabled)","answers":["crates/forge-services/src/types/service/mod.rs:234: '<label> did not start: servers are switched off'","crates/forge-services/src/error.rs:87: 'servers are switched off (FORGE_SERVERS=off)'"]}],
  enforce="the type service maps a Refusal with ServiceError::refused and keeps it typed (same door as 'service error of a lifecycle refusal'; the two records merge in the rework)")
# implementation-less concepts: give their sites
m("notifications an LSP client read",status="single",owner_now="crates/forge-tests/src/lsp.rs:20",owner_should="forge_tests::lsp",add_impl={"crates/forge-tests/src/lsp.rs:20":"test"},enforce="harness field; remove it or read it")
m("formatting options of a served formatting ask",status="single",owner_now="crates/forge-sdk/src/lsp.rs:218",owner_should="forge_sdk::lsp",add_impl={"crates/forge-sdk/src/lsp.rs:218":"owner"},enforce="the options come from the tool file's served ask (forge-packs ServedAsk), not a literal")
m("documented roles that the code does not have",status="no-owner",owner_now="none",owner_should="forge_sdk (doc comments of lsp.rs, ecosystem.rs, types.rs)",add_impl={"crates/forge-sdk/src/lsp.rs:25":"local"},enforce="DOC: rustdoc reviewed against the code; no mechanical door")
m("item names reused across crates",status="no-owner",owner_now="none",owner_should="n/a (naming)",enforce="CI pattern: a public item name exported by two crates fails the architecture script")
m("poll interval of a connection",status="single",owner_now="crates/forge-services/src/types/service/connections.rs:259",owner_should="forge_services::policy",add_impl={"crates/forge-services/src/types/service/connections.rs:259":"local"},enforce="the interval is a Waits cell (policy.rs); no Duration literal in connections.rs")
m("server with another fingerprint",status="single",owner_now="crates/forge-services/src/start.rs:119",owner_should="forge_services::start",add_impl={"crates/forge-services/src/start.rs:119":"owner"},enforce="Starter::ensure is the one replacement of a stale server; a spec test 06.116 pins it")
m("server of a language",status="single",owner_now="crates/forge-app/src/servers.rs:157",owner_should="forge_services::types::config",add_impl={"crates/forge-app/src/servers.rs:157":"delegate"},enforce="the entry choice (first serve.types.servers entry whose version range holds) is made once in config::prepare; a spec test 06.125 pins it")
m("supervision record update",status="multi-differ",owner_now="crates/forge-services/src/lifecycle.rs:131",owner_should="forge_services::lifecycle",
  add_impl={"crates/forge-services/src/lifecycle.rs:131":"owner","crates/forge-services/src/start.rs:76":"copy","crates/forge-services/src/start.rs:204":"copy","crates/forge-services/src/types/service/host.rs:97":"delegate"},
  differences=[{"input":"a server that restarted 3 times in its window, then ends","answers":["crates/forge-services/src/lifecycle.rs:131 Supervisor::step: keeps restarts and notes","crates/forge-services/src/start.rs:76 save_ended: writes Supervisor::new (absent, no restarts, no notes)"]},
               {"input":"forge status of a Ready record whose server is gone","answers":["crates/forge-services/src/lifecycle.rs:131: no transition taken","crates/forge-services/src/start.rs:204 status: maps Ready/Starting to Absent itself"]}],
  enforce="every record write is Supervisor::step under one record lock (forge-core lock_file); save_ended steps Event::Exited instead of writing a fresh Supervisor")
addf("supervision record update",F("DR10","crates/forge-services/src/start.rs:76","The server process rewrites its supervision record outside step: save_ended overwrites it with a fresh Supervisor (absent, no restarts, no notes), erasing the restart window and the notes forge status shows (06.118), and status() maps Ready/Starting to Absent itself, a transition step never makes.","drift",
  ev="start.rs:76-78 `pub fn save_ended(place: &Place, label: &str) { let _ = save_record(place, &Supervisor::new(label)); }`; start.rs:208-210 `State::Ready { .. } | State::Starting => State::Absent`",
  others=["crates/forge-services/src/lifecycle.rs:131","crates/forge-services/src/types/service/host.rs:97","crates/forge-services/src/start.rs:204"],gap="G1",src=["conv/fresh-r1:24"]))
m("module dependency direction in forge-services",status="no-owner",owner_now="none",owner_should="forge_services (module map: error and socket below server and lifecycle; rpc below child)",enforce="CI pattern: module-level dependency check in scripts/ci/architecture.py")
# ---------- fresh finds on concepts with no other place ----------
addf("LSP method a server is asked",F("DUP","crates/forge-sdk/src/lsp.rs:193","ServedAsk names each LSP method in serde renames, then forge-sdk dispatches on the variant and writes the method again as literals; the formatting options are bare literals.","smell",
  ev="crates/forge-packs/src/model/support.rs:236-246 ServedAsk `#[serde(rename)]`; crates/forge-sdk/src/lsp.rs:193 \"workspace/diagnostic\", :207 \"textDocument/diagnostic\", :225 \"textDocument/formatting\"",
  others=["crates/forge-packs/src/model/support.rs:236","crates/forge-sdk/src/lsp.rs:207","crates/forge-sdk/src/lsp.rs:225"],gap="G1",src=["conv/fresh-r0:19"]))
addf("why the type service gave no answer",F("DUP","crates/forge-services/src/types/service/connections.rs:252","The text of a Failure kind is written next to the kind on both sides of the socket instead of being derived from it; 'its asker stopped waiting' has no Failure variant and goes out as a generic Failed with a fixed text.","smell",
  ev="client.rs:39 TypesError::Stopping 'the type service is stopping'; connections.rs:252 `Response::failed(Failure::Stopping, \"the type service is stopping\")`; connections.rs:264 and service/mod.rs:478 'its asker stopped waiting' as Failure::Failed",
  others=["crates/forge-services/src/types/client.rs:39","crates/forge-services/src/types/service/connections.rs:264","crates/forge-services/src/types/service/mod.rs:478"],gap="G1",src=["conv/fresh-r0:13"]))
addf("a type-service answer",F("DR4","crates/forge-services/src/types/mod.rs:153","A one-of answer modelled as independent Options (error without failure, or verdicts and served together, are representable); a language's state is spread over three collections of Status that can disagree; notes cross as Vec<String> losing their NoteKind.","smell",
  ev="types/mod.rs:153 `Response{error:Option,failure:Option,status:Option,verdicts:Option,diagnostics:Option,served:Option,stopping:bool}`; :126 Status servers/failed/loading",
  others=["crates/forge-services/src/types/mod.rs:126"],gap="G1",src=["conv/fresh-r0:6"]))
# ---------- ver/g05 missed (free text) as proper findings ----------
drop("running a forge serve target","ver/g05:missed0")
m("starting the type service under its lifecycle",add_impl={"crates/forge-services/src/serve.rs:102":"copy"})
addf("starting the type service under its lifecycle",F("DUP","crates/forge-services/src/serve.rs:102","`forge serve lsp` (LspProxy) re-does types::client::ensure (Starter::ensure + TypesClient::new + load mapped to ServiceError::Unavailable) with load(None) instead of the unit's configuration fingerprint: a fourth implementation of starting the type service.","drift",
  ev="serve.rs:102-105 `let running = sw.starter().ensure(&ServerName::Types, &place, &label(), &service::fingerprint(sw.root))?; .. let client = TypesClient::new(&running.socket, \"\", WAITS); client.load(None)..`; client.rs:269-271 `client.load(Some(&config.fingerprint))`",
  others=["crates/forge-services/src/types/client.rs:260"],src=["ver/g05:missed0"]))
drop("forge serve words of a server","ver/g05:missed1")
addf("forge serve words of a server",F("DEAD","crates/forge-services/src/server.rs:46","The ServerName::Mcp arm of serve_args has no caller path: no Starter ever ensures an MCP server; ServerName::Mcp is built only for status (forge-app report/sources/machine.rs:187).","smell",
  ev="server.rs:46-48 ServerName::Mcp arm of serve_args",others=["crates/forge-app/src/report/sources/machine.rs:187"],src=["ver/g05:missed1"]))
drop("starting the type service under its lifecycle","ver/g05:missed2")
addf("starting the type service under its lifecycle",F("ERR","crates/forge-services/src/start.rs:130","Starter::ensure steps the supervisor with Event::SwitchedOff and drops the returned effects; for a Ready/Starting record the transition returns Effect::Stop, which nothing performs: a decision's effect silently discarded while the record is saved as Disabled.","smell",
  ev="start.rs:129-131 `sup.step(Event::SwitchedOff, now(), self.supervision); save_record(place, &sup)?; return Err(ServiceError::Disabled);`",others=["crates/forge-services/src/lifecycle.rs:135"],src=["ver/g05:missed2"]))
drop("lifecycle transition of a server","ver/g05:missed3")
addf("lifecycle transition of a server",F("DR10","crates/forge-services/src/lifecycle.rs:136","Arm order: (State::Disabled, _) precedes (_, Event::Answering), so a Disabled record stays Disabled even when a running service answers with the wanted fingerprint; Starter::ensure then refuses (Disabled) a service that is up.","defect",
  ev="lifecycle.rs:136-139 `(State::Disabled, _) => ..` before `(_, Event::Answering(..)) => Ready`",
  others=["crates/forge-services/src/start.rs:129"],inp="FORGE_SERVERS=off forge check (record saved Disabled), then a SessionStart starts the service through the hook, then forge check with servers on: ensure loads Disabled, the Answering step keeps Disabled, and it returns Err(Disabled) while the service answers",src=["ver/g05:missed3"]))
addf("starting the type service under its lifecycle",F("DR10","crates/forge-app/src/hook/runtime/types.rs:91","The SessionStart hook never reads the supervision record, and lifecycle.rs:139 `(_, Event::Answering(..)) => Ready` turns a GaveUp/Failed record back to Ready at the next Starter::ensure: 06.118's gave-up is undone by any session start.","defect",
  ev="hook/runtime/types.rs:93 `if world.env.servers() == Switch::Off || service.client.register(session).is_ok() { return None; }` then spawns; lifecycle.rs:139 `(_, Event::Answering(..)) => Ready`",
  others=["crates/forge-services/src/lifecycle.rs:139","crates/forge-services/src/start.rs:119"],inp="the type service exits 5 times within 5 minutes (record GaveUp); a new Claude Code session starts: the hook spawns it regardless, and the next forge check's ensure sees it answering and saves Ready, so the restart limit never holds",src=["ver/g05:missed4"]))
drop("answer of an instance request","ver/g05:missed5")
addf("answer of an instance request",F("ERR","crates/forge-services/src/types/service/mod.rs:355","The Request::Served guard computes self.not_by(&slot, &by) twice and unwrap_or_default()s an Option it has just matched Some.","smell",
  ev="service/mod.rs:355-356 not_by computed in the guard and again in the arm with unwrap_or_default()",src=["ver/g05:missed5"]))
addf("crate root of forge-services",F("DOC","crates/forge-services/README.md:31","The README names a 'forge-hooks' SessionEnd and the Leaving result; no forge-hooks crate exists and the only caller discards Leaving.","smell",
  ev="crates/forge-services/README.md:31 'forge-hooks' SessionEnd ... Leaving",src=["ver/g05:missed6"]))
drop("one relayed client message","ver/g05:missed7")
addf("one relayed client message",F("DUP","crates/forge-services/src/types/service/relay.rs:81","The relay classifies client messages with its own match on method/id instead of JsonRpc::incoming; a notification carrying \"id\": null misses its (method, None) arm and is forwarded to the server as a request, so its document is not recorded in Docs and a restarted server is not shown it (06.137).","defect",
  ev="relay.rs:81-104 match on (method, id) with `id` not filtered for null; sdk types.rs:509 `msg.get(\"id\").filter(|i| !i.is_null())`",
  others=["crates/forge-sdk/src/types.rs:509"],inp="an LSP client sends {\"jsonrpc\":\"2.0\",\"id\":null,\"method\":\"textDocument/didOpen\",..}: the relay sends it to the server as a request with id null and Docs never records the open document",src=["ver/g05:missed7"]))
drop("a file's diagnostics now and at base","ver/g05:missed8")
addf("text of a file a server is shown",F("DR9","crates/forge-ecosystems/src/type_server.rs:357","TypeService::diagnose shows the base text with self.server.show (bypassing texts) and then `?` on diagnostics; on that error the server keeps the base text while texts holds the previous one, so the next sync() does not re-show the file.","defect",
  ev="type_server.rs:357-360 `self.server.show(&path, &b); self.server.diagnostics(&path, &f.path)?`",
  others=["crates/forge-ecosystems/src/type_server.rs:94"],inp="a diagnostics question whose base diagnostics request fails (server error): the server is left with the base text; the next question on the unchanged file calls sync(), texts still equals the disk text, nothing is re-shown and the answer is about the base text",src=["ver/g05:missed8"]))
# ---------- unplaced g05 fam findings on ARCHITECTURE/spec ----------
def famf(k,i,code,at,what,sev,ev,others=()):
    addf(k,F(code,at,what,sev,ev=ev,others=others,src=['fam/g05:F%d'%i]))
famf("a project's servers",116,"DOC","ARCHITECTURE.md:38","ARCHITECTURE.md's Crates section does not name 'servers of a project prepared from the plan' among forge-app's concepts.","smell","crates/forge-app/src module list")
famf("diagnostics a server gives for a served operation",117,"DOC","ARCHITECTURE.md:38","ARCHITECTURE.md's Crates section does not name served operations among forge-tools' concepts.","smell","crates/forge-tools/src module list")
famf("MCP pass-through of a session",118,"DOC","ARCHITECTURE.md:38","ARCHITECTURE.md's Crates section does not name the MCP pass-through proxy among forge-services' concepts.","smell","crates/forge-services/src module list")
famf("the repository's running type service",119,"DOC","ARCHITECTURE.md:38","ARCHITECTURE.md's Crates section does not name the server host per repository, instance identity, sockets and lock among forge-services' concepts.","smell","crates/forge-services/src module list")
famf("relaying an LSP client to a slot's server",120,"DOC","ARCHITECTURE.md:38","ARCHITECTURE.md's Crates section does not name the LSP relay for external clients.","smell","crates/forge-services/src module list")
famf("what a language adds to the type server skeleton",121,"DOC","ARCHITECTURE.md:38","ARCHITECTURE.md's Crates section does not name the type-server skeleton for pack type-service code in forge-ecosystems.","smell","crates/forge-ecosystems/src module list")
famf("waiting until a deadline",122,"DOC","ARCHITECTURE.md:85","ARCHITECTURE.md says forge-core is the only crate that touches the clock (INV6: no clock in library crates), while the documented decision behind clippy.toml lets library crates read the monotonic Instant::now directly (forge-services start.rs:164, control.rs:61): the architecture text and the practice disagree (the Instant::now reads themselves were refuted as violations in close/c10-dr).","drift","grep Instant::now outside forge-core; clippy.toml disallows SystemTime::now only",others=["crates/forge-services/src/start.rs:164","crates/forge-services/src/control.rs:61","clippy.toml:10"])
famf("place of a server on disk",156,"DRIFT","spec/12-distribution.md:206","The state-root layout of spec 12 Formats is owned by forge-core's Home per ARCHITECTURE, but <repo-id>/rules/, <repo-id>/runs/, <repo-id>/activation.json, <server>.starting, <server>.supervision.json and tools/failures.json are joined in forge-check, forge-app, forge-services and forge-tools.","drift","state.join(format!(\"{stem}.starting\")) and the other joins",others=["crates/forge-check/src/run.rs:205","crates/forge-check/src/scratch.rs:16","crates/forge-app/src/activate.rs:109","crates/forge-services/src/server.rs:90","crates/forge-tools/src/provision.rs:408"])
famf("forge serve words of a server",157,"DUP","spec/06-tools.md:149","Chapter 06 defines two server kinds (types, mcp; LSP clients relayed through the type service); the glossary in 01 defines three, including lsp.","drift","06 Definitions 'There are two server kinds'; 01 glossary 'of a server kind types, lsp or mcp'",others=["spec/01-principles.md:481"])
famf("a server as apply writes it",158,"DOC","spec/06-tools.md:824","06.142 states no observable behaviour; it points to chapters 09 and 10, while the spec README requires each behaviour to become one test.","smell","'What apply writes for an MCP server ... and how hooks treat its tools ... are in 10 and 09.'",others=["spec/10-apply.md","spec/09-session.md"])
m("declarations of a type and its supertypes",owner_now="none")
m("file uri of a path",patch_findings={"DUP crates/forge-core/src/file_uri.rs:13":{"severity":"drift","others":["crates/forge-core/src/file_uri.rs:19","crates/forge-ecosystems/src/python/modules.rs:61"],"what":"uri() encodes real.to_string_lossy(), so a non-UTF-8 path becomes U+FFFD in its URI, while path_of decodes bytes: the owner's encoder and decoder do not round-trip, beside the forge-ecosystems modules.rs copy of path_of.","evidence":"file_uri.rs:13-15 uri() over to_string_lossy(); :19-24 path_of decodes percent-encoded bytes"}})
m("whether a rule needs the type service",patch_findings={"DUP crates/forge-model/src/plan.rs:244":{"severity":"drift","others":["crates/forge-app/src/servers.rs:165"],"what":"De-duplicating a rule's type tools is done twice: type_tools' dedup() only removes adjacent duplicates ([T, U, T] stays), and its only list consumer (forge-app servers.rs:165) de-duplicates again, so no output differs today but nothing keeps the two in step."}})
def ai(k,d): M.setdefault(k,{}).setdefault('add_impl',{}).update(d)
ai("framed message written",{"crates/forge-services/src/rpc.rs:63":"owner","crates/forge-services/src/mcp/proxy.rs:98":"copy"})
ai("diagnostics a change added",{"crates/forge-check/src/exec/mod.rs:413":"copy","crates/forge-extensions/src/python/whole.rs:40":"copy"})
ai("a tool's type-service language",{"crates/forge-check/src/run/jobs.rs:160":"copy"})
ai("byte offset of an LSP position",{"crates/forge-sdk/src/lsp.rs:250":"copy"})
ai("control answer envelope",{"crates/forge-services/src/types/mod.rs:153":"owner"})
drop("starting a server detached under its lock","fam/g05:F163")  # refuted by close/c10-dr: documented decision allows monotonic Instant::now
m("what the type service is told",patch_findings={"ERR crates/forge-app/src/hook/runtime/types.rs:67":{"severity":"smell","what":"TypesEffect::Start returns on the first unit whose registration fails, so later units are not loaded (registration is unaddressed: a failure for one unit is the service not answering, which the next would hit too, so this is marginal; ver g05 F84 unsure on the defect).","input":""}})
m("client waits table",enforce="Waits values only in forge-services policy.rs; the hook's ping/question waits move beside its answer/start waits in Budgets (DR13; see g07 'hook waits on a type service'); CI pattern: no `Waits {` literal outside policy.rs and the hook budgets")
json.dump(M,open('manual.json','w'),indent=1)
print(len(M))
