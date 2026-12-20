import json,re,collections
exec(open('multi.py').read())
sel=json.load(open('sel.json')); extra=json.load(open('extra.json'))
fsel=json.load(open('fsel.json')); fex=json.load(open('fextra.json'))
fex.sort(key=lambda f:(f.get('code',''),f.get('at','')))
fsel.sort(key=lambda f:(f.get('code',''),f.get('at','')))
def norm(a): 
    a=(a or '').strip()
    return a if (not a or a.startswith(('crates/','packs/','spec/','.github','docs/','ARCH'))) else 'crates/'+a
F=[]
def add(code,at,others,what,evidence,severity,inp,concept=''):
    F.append(dict(code=code,at=norm(at),others=[norm(o) for o in others],what=what,evidence=evidence,severity=severity,input=inp,concept=concept))
for f in fsel:
    add(f['code'],f.get('at'),f.get('others') or [],f.get('what') or '',f.get('evidence'),f.get('severity'),f.get('input') or '',f.get('concept') or '')
keep_ex=[0,1,2,3,4,5,6,9,14,15,17,20,21,23,25,28,29,30,32,33,34,36,39,40,41,42,43,44,45,47,49,50,59,60,61,67,68,69,79,85,86,87,88,89]
for i in keep_ex:
    f=fex[i]
    at=f.get('at') or ''
    if not at: at='ARCHITECTURE.md (Crates: '+(f.get('concept') or '')+')'
    add(f['code'],at,f.get('others') or [],f.get('what') or f.get('concept') or '',f.get('evidence'),f.get('severity'),f.get('input') or '',f.get('concept') or '')
# merges: same concept DUP across places -> one
MERGE=[  # (keep index by (code,at)), drop list of (code,at)
 (('DUP','crates/forge-app/src/report/sources/machine.rs:187'),[('DUP','crates/forge-app/src/report/sources/machine.rs:186')]),
 (('DUP','crates/forge-sdk/src/lsp.rs:253'),[('DUP','crates/forge-ecosystems/src/lsp.rs:213'),('DUP','crates/forge-services/src/types/service/docs.rs:83')]),
 (('DUP','crates/forge-sdk/src/lsp.rs:309'),[('DUP','crates/forge-ecosystems/src/type_server.rs:296')]),
 (('DUP','crates/forge-sdk/src/lsp.rs:356'),[('DUP','crates/forge-ecosystems/src/lsp.rs:307')]),
 (('DUP','crates/forge-sdk/src/lsp.rs:207'),[('DUP','crates/forge-ecosystems/src/lsp.rs:82')]),
 (('DUP','crates/forge-tools/src/served.rs:186'),[('DUP','crates/forge-ecosystems/src/lsp.rs:316')]),
 (('DUP','crates/forge-sdk/src/lsp.rs:82'),[('DUP','crates/forge-ecosystems/src/typescript/tsserver.rs:69')]),
 (('DUP','crates/forge-sdk/src/types.rs:501'),[('DUP','crates/forge-services/src/types/service/relay.rs:48')]),
 (('DUP','crates/forge-packs/src/load/checks.rs:257'),[('DUP','crates/forge-check/src/run/base.rs:197')]),
 (('DUP','crates/forge-app/src/hook/runtime/types.rs:91'),[]),
 (('DUP','crates/forge-core/src/relpath.rs:50'),[('DUP','crates/forge-tools/src/served.rs:138')]),
 (('DUP','crates/forge-core/src/shell.rs:4'),[('DUP','crates/forge-app/src/activate.rs:171')]),
]
def find(code,at): return [i for i,f in enumerate(F) if f['code']==code and f['at']==at]
drop=set()
for (kc,ka),ds in MERGE:
    ks=find(kc,ka)
    if not ks: print('MISSING keep',kc,ka); continue
    k=ks[0]
    # same code & place duplicates
    for j in ks[1:]:
        F[k]['others']=sorted(set(F[k]['others'])|set(F[j]['others'])); 
        if F[j]['input'] and F[j]['input'] not in F[k]['input']: F[k]['input']=(F[k]['input']+' | '+F[j]['input']).strip(' |')
        if F[j]['severity']=='defect': F[k]['severity']='defect'
        drop.add(j)
    for dc,da in ds:
        for j in find(dc,da):
            F[k]['others']=sorted((set(F[k]['others'])|set(F[j]['others'])|{F[j]['at']})-{F[k]['at']})
            if F[j]['input'] and F[j]['input'] not in F[k]['input']: F[k]['input']=(F[k]['input']+' | '+F[j]['input']).strip(' |')
            if F[j]['what'] not in F[k]['what']: F[k]['what']+=' '+F[j]['what']
            if F[j]['severity']=='defect' or (F[j]['severity']=='drift' and F[k]['severity']=='smell'): F[k]['severity']=F[j]['severity']
            drop.add(j)
# generic same code+at dedupe
seen={}
for i,f in enumerate(F):
    if i in drop: continue
    key=(f['code'],f['at'])
    if key in seen:
        k=seen[key]; F[k]['others']=sorted(set(F[k]['others'])|set(f['others']))
        if f['what'] not in F[k]['what']: F[k]['what']+=' '+f['what']
        if f['input'] and f['input'] not in F[k]['input']: F[k]['input']=(F[k]['input']+' | '+f['input']).strip(' |')
        drop.add(i)
    else: seen[key]=i
F=[f for i,f in enumerate(F) if i not in drop]
# upgrades from code reading
for f in F:
    if f['code']=='DUP' and f['at']=='crates/forge-check/src/run/base.rs:201':
        f['severity']='defect'
        f['what']+=" Verified: TypesServe.watch is documented 'empty: any' (forge-packs tool_serve.rs:195, forge-services config.rs:52); only the service honours it."
    if f['code']=='DUP' and f['at']=='crates/forge-app/src/servers.rs:388':
        f['severity']='defect'; f['input']="without_forge word '{name}' (package_vars' name of the tool) stays literal in .mcp.json; mcp_entry names it {tool}. A release pin gets {package}=tool id in mcp_entry and no value in package_vars."
    if f['code']=='DUP' and f['at']=='crates/forge-services/src/control.rs:54':
        f['input']="stop while the service is already stopping: control::stop returns Ok after waiting for the socket; TypesClient::stop returns Err(Stopping) without waiting"
    if f['code']=='DUP' and f['at']=='crates/forge-services/src/mcp/mod.rs:97':
        f['input']="a start.args word '{root}': prepare fills it with the repository; mcp_entry leaves it literal in the .mcp.json fallback command"
for f in F:
    if f['code']=='DUP' and f['at']=='crates/forge-model/src/plan.rs:244':
        f['severity']='drift'; f['what']+=" Verified: its only list consumer (forge-app servers.rs:165) de-duplicates again, so no output differs today."
# new findings from rows and code reading
N=[
("ERR","crates/forge-services/src/types/client.rs:280",[],"client::relay (forge serve lsp) connects and reads the relay answer with no read or write timeout, unlike socket::opened; a service that accepts but never answers leaves the LSP client's process blocked forever.","let stream = UnixStream::connect(&client.socket).map_err(unavailable)?; ... from_service.read_line(&mut line)","defect","type service busy or hung on its host thread: `forge serve lsp python` never returns and the editor waits indefinitely","one JSON-line call on a socket"),
("DUP","crates/forge-app/src/hook/cache.rs:265",["crates/forge-app/src/servers.rs:258","crates/forge-app/src/report/sources/machine.rs:179","crates/forge-app/src/servers.rs:195"],"Which MCP servers a project has is selected three ways: apply (mcp_holding: active pack and a holding language), hooks (every catalog tool with serve.mcp), status (tools the plan's table resolves), and the type service's relays (every catalog tool's serve.mcp languages).","catalog.tools().filter_map(|t| Some(server_of(t.id.to_string(), t.serve.as_ref()?.mcp.as_ref()?)))","drift","a serve.mcp tool of an inactive pack: no .mcp.json entry, yet hooks classify and refuse its tools by name and the type service relays its languages","MCP servers set up in a project"),
("DUP","crates/forge-services/src/types/config.rs:230",["crates/forge-tools/src/served.rs:250","crates/forge-core/src/template.rs:83"],"'A string that is only one placeholder' is decided in config.rs lone_placeholder and inline in served.rs filled; forge-core template owns placeholders.","s.strip_prefix('{').and_then(|s| s.strip_suffix('}')).filter(|n| !n.contains(['{', '}']))","drift","","template with named values filled"),
("DUP","crates/forge-app/src/servers.rs:421",["crates/forge-core/src/template.rs:83"],"project_files fills {name} by str::replace and repeats a {languages} line itself instead of template::fill / per_value.","text.replace(\"{name}\", &quoted)","drift","","template with named values filled"),
("INV3","crates/forge-services/src/start.rs:164",["crates/forge-services/src/child.rs:153","crates/forge-services/src/control.rs:62","crates/forge-services/src/lock.rs:33","crates/forge-app/src/hook/runtime/types.rs:96","crates/forge-app/src/pack/judge.rs:95","crates/forge-services/src/types/service/connections.rs:259"],"The clock enters library crates outside the Clock port: Instant::now and thread::sleep in poll loops, although Starter itself holds &Clock.","let until = Instant::now() + self.supervision.start_wait;","smell","","polling until a deadline"),
("ERR","crates/forge-app/src/pack/test.rs:156",["crates/forge-app/src/pack/test.rs:136","crates/forge-app/src/pack/test.rs:164"],"Pack test's started type services: a poisoned gate reads as closed (None) and stop errors are dropped.","stop error ignored; poisoned gate -> None","smell","",""),
("LIT","crates/forge-app/src/servers.rs:288",["crates/forge-app/src/servers.rs:347"],"'project' fallback repository name and the 'packages' probe key are text literals in engine code.","map_or_else(|| \"project\".to_owned(), ...); r.values.get(\"packages\")","smell","",""),
("ERR","crates/forge-app/src/report/sources/machine.rs:185",[],"forge status skips an MCP server whose name does not parse as a PathComponent and any server whose Place cannot be made, silently.","if let Ok(server) = forge_core::ids::PathComponent::parse(&m) { ... } let Ok(place) = Place::of(..) else { continue; };","smell","",""),
("ERR","crates/forge-app/src/hook/decide/mod.rs:407",["crates/forge-app/src/hook/decide/mod.rs:416"],"When the session plan cannot be read, a server tool call is Other and names no paths: its refusal (09.49) and the internals refusal on its paths are skipped.","(Tool::Server { server, tool, .. }, Ok(plan)) => plan.server_tool(server, tool), _ => ServerTool::Other","defect","a corrupted session plan cache: a refused serena tool (09.49) is allowed","kind of a server's tool (read, edit, refused)"),
("DUP","crates/forge-check/src/exec/astgrep.rs:136",["crates/forge-check/src/exec/pattern.rs:173"],"typed() reads files with its own read+is_binary closure (copy of pattern::run's read); an unreadable file is skipped silently.","own read + is_binary closure","drift","",""),
("LIT","crates/forge-ecosystems/src/typescript/types.rs:46",["crates/forge-ecosystems/src/typescript/types.rs:292"],"TypeScript source/declaration extension lists written twice in Rust (preload, without_ext): language data in an engine-side crate.","extension lists","smell","",""),
("ERR","crates/forge-ecosystems/src/python/types.rs:413",[],"A hierarchy item without a uri is read as the empty path (declared_in of '').","item[\"uri\"].as_str().unwrap_or(\"\")","smell","",""),
("NAME","crates/forge-ecosystems/src/python/types.rs:254",["crates/forge-sdk/src/types.rs:342"],"A fn-local alias named Asked shadows forge_sdk::types::Asked.","type Asked = ...","smell","",""),
("ERR","crates/forge-sdk/src/lsp.rs:350",[],"language_id gives an empty language id when neither the extension nor '*' is in the server's languages; didOpen is then sent with languageId ''.","cloned().unwrap_or_default()","smell","a .pyi file with a server entry listing only py",""),
("ERR","crates/forge-services/src/child.rs:35",["crates/forge-services/src/child.rs:128","crates/forge-services/src/child.rs:146"],"A child's stderr log that cannot be opened silently becomes io::sink; stderr copy errors are ignored; a poisoned process lock counts as exited.","append(path).map_or_else(io::sink...)","smell","",""),
("ERR","crates/forge-services/src/mcp/proxy.rs:167",["crates/forge-services/src/mcp/proxy.rs:180"],"The replayed MCP handshake's send results and the restart's drive result are ignored; a failed restart is read back from state.","let _ = ... ; result of drive ignored","smell","",""),
("ERR","crates/forge-services/src/server.rs:143",[],"Server log write errors are ignored.","let _ = writeln!(...)","smell","",""),
("ERR","crates/forge-services/src/start.rs:97",[],"Stopping a stale server: the stop error is dropped, then the start proceeds against a socket that may still answer.","let _ = control::stop(self.socket, ...)","smell","",""),
("DR4","crates/forge-services/src/types/client.rs:201",["crates/forge-services/src/types/diag.rs:8","crates/forge-services/src/types/mod.rs:57"],"`warnings: bool` carries which severities count.","pub fn diagnostics(&self, lang: &str, files: &[DiagFile], warnings: bool)","smell","",""),
("ERR","crates/forge-services/src/types/service/connections.rs:90",[],"A poisoned lock makes ping answer no status and 0 sessions.","poisoned lock -> None status / 0 sessions","smell","",""),
("ERR","crates/forge-core/src/file_uri.rs:13",[],"uri() falls back to the path as given when canonicalize fails (documented): two spellings of one file give two URIs.","canonicalize(..).unwrap_or(path)","smell","a file not yet created: its uri is not canonical, a later one is",""),
("NAME","crates/forge-packs/src/model/tool_serve.rs:59",["crates/forge-packs/src/model/files.rs:447"],"Two pub types named Names in one crate (platform names vs file names); tuple field pub.","pub struct Names(pub Vec<(String, String)>);","smell","",""),
("INV7","crates/forge-packs/src/model/tool_serve.rs:511",["crates/forge-app/src/host/hooks.rs:93"],"OtherTools variants name Claude Code tool kinds (MultiEdit/Read) in forge-packs model.","enum OtherTools { ... }","smell","",""),
("DR3","crates/forge-apply/src/desired/mod.rs:330",["crates/forge-apply/src/desired/mod.rs:343"],"Builder::servers branches inline on SettingsTarget::Shared and parses plugin ids with split('@').","if self.inputs.settings == SettingsTarget::Shared { ... plugin.split('@').next()","smell","",""),
("DUP","crates/forge-tools/src/serve.rs:67",["crates/forge-app/src/environments.rs:221","crates/forge-tools/src/launch.rs:141"],"Sorted read_dir + one-segment glob match written three times, with different hidden-file rules.","Hidden::Matched vs Dialect::FILES","drift","a hidden candidate file '.x/bin': first_match finds it, launch::identities does not",""),
("ERR","crates/forge-app/src/servers.rs:325",["crates/forge-core/src/relpath.rs:84"],"environment_files: Globs::new(..).unwrap_or_default() drops every environment file when one role glob is invalid; the unit prefix is built with format! instead of relpath::join (DR5 arm `_ if unit.is_empty()`).","Globs::new(&patterns, Dialect::FILES).unwrap_or_default()","defect","one type_environment role glob invalid in a unit: the type service is never restarted when pyproject.toml changes (06.128)","environment files of a unit as globs"),
("VIS","crates/forge-services/src/rpc.rs:50",["crates/forge-services/src/rpc.rs:55","crates/forge-services/src/rpc.rs:63","crates/forge-services/src/socket.rs:105","crates/forge-services/src/error.rs:102","crates/forge-services/src/child.rs:62","crates/forge-services/src/child.rs:91","crates/forge-services/src/child.rs:106","crates/forge-services/src/types/service/host.rs:34","crates/forge-services/src/types/service/mod.rs:39"],"rpc read/write fns, socket::call, CallError, child Input/Spawn/Child, HostWorld and ServiceWorld are pub but used only inside forge-services (rows; complements the lib.rs VIS finding).","pub fn read_frame / pub fn write_frame / pub struct Input","smell","",""),
("DOC","crates/forge-sdk/src/lsp.rs:190",[],"workspace(): the comment says the held previousResultId is the workspace folder's, but it uses self.root.1, the repository URI (and the value 'forge' is a bare literal).","let held = [json!({\"uri\": self.root.1, \"value\": \"forge\"})];","smell","",""),
]
for n in N: add(*n)
json.dump(F,open('findings_merged.json','w'),indent=1)
print(len(F)); print(collections.Counter(f['code'] for f in F))
