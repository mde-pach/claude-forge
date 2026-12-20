import json
LP='../ledger.jsonl'
L=[json.loads(l) for l in open(LP)]
idx={r['concept']:i for i,r in enumerate(L)}
fresh=[]
def F(code,family,at,others,what,evidence,severity,inp,gap,src):
    return {"code":code,"family":family,"concept":"","at":at,"others":others,"what":what,"evidence":evidence,
            "severity":severity,"input":inp,"verdict":"confirmed","gap":gap,"src":src}
def add_to(concept,f,impls=(),diffs=()):
    r=L[idx[concept]]
    have={i['at'] for i in r['implementations']}
    for im in impls:
        if im['at'] not in have: r['implementations'].append(im); have.add(im['at'])
    r['differences']=r.get('differences',[])+list(diffs)
    if len(r['implementations'])>1 and r['status']=='single':
        r['status']='multi-differ' if r['differences'] else 'multi-same'
    if r['differences'] and r['status']=='multi-same': r['status']='multi-differ'
    f['concept']=r['concept']
    r.setdefault('findings',[]).append(f)
    r.setdefault('sources',[]).extend(f['src'])
    fresh.append(f)

# a01
add_to("shell command action environment and placeholders",
 F("GAP","tool-run","crates/forge-packs/src/load/items/rule.rs:33",["crates/forge-check/src/exec/shell.rs:186","spec/04-rules-and-policies.md:292","crates/forge-packs/src/load/packs.rs:83"],
   "04.73: in a shell command's `{setting.<key>}`, 'a key the pack's settings Shape does not declare is refused at load'. The loader turns a shell action into Action::Shell without reading its placeholders, and no load check compares a `setting.` key with the pack's settings Shape; at run time an undeclared key expands to the empty word like an unset one.",
   "rule.rs:33 `wr::Action::Shell(s) => { ... Some(Action::Shell { script: s.shell.clone(), tools }) }`; shell.rs:186 `else if let Some(key) = n.strip_prefix(\"setting.\") { ... Some(serde_json::Value::Null) | None => String::new()`; no `setting.` in crates/forge-packs/src/load",
   "defect","a pack whose settings Shape declares only `word` and a shell action `[ \"{setting.wrod}\" = hello ]`: the pack loads with no issue and the check always runs with an empty word.",
   "value-flow",["final/sweep-r2-0:F1"]),
 impls=[{"at":"crates/forge-packs/src/load/items/rule.rs:33","kind":"local"}])
# a16
add_to("install.sh download source",
 F("DRIFT","docs-ci","install.sh:53",["install.sh:51","spec/12-distribution.md:55"],
   "12.10: the script downloads over HTTPS only, redirects included, unless the URL itself is plain HTTP. The curl branch passes --proto and --proto-redir; the wget fallback passes neither, so with wget a redirect from HTTPS to plain HTTP is followed.",
   "install.sh:51 `fetch() { curl --proto \"$proto\" --proto-redir \"$proto\" -fsSL ...`; install.sh:53 `fetch() { wget -q -T 15 -O \"$2\" \"$1\"; }`",
   "defect","a machine without curl and an https mirror (FORGE_DOWNLOAD_URL) that answers 302 to an http:// URL: wget downloads SHA256SUMS and the archive over plain HTTP.",
   "value-flow",["final/sweep-r2-0:F16"]),
 impls=[{"at":"install.sh:51","kind":"local"},{"at":"install.sh:53","kind":"local"}],
 diffs=[{"input":"https URL answered by a redirect to http://","answers":["install.sh:51 curl: refused (--proto-redir =https)","install.sh:53 wget: followed"]}])
# a23
add_to("pack settings handed to an extension",
 F("DUP","documents-config","crates/forge-check/src/exec/action/code.rs:165",["crates/forge-app/src/pipeline.rs:331","crates/forge-check/src/run/unit_data.rs:33","crates/forge-check/src/exec/shell.rs:187"],
   "A pack with no settings section in forge.yaml is defaulted in each consumer: the setup request (pipeline.rs) and the check request (code.rs) each write unwrap_or(Value::Null), UnitData keeps the Option, and the shell placeholder turns None into the empty word. They agree today; nothing owns 'the settings of a pack without a section'.",
   "pipeline.rs:331 `self.loaded.config.settings.get(code.pack()).cloned().unwrap_or(Value::Null)`; code.rs:165 `settings: unit.settings.clone().unwrap_or(Value::Null)`",
   "smell","","value-flow",["final/sweep-r2-0:F23"]),
 impls=[{"at":"crates/forge-check/src/exec/action/code.rs:165","kind":"local"},{"at":"crates/forge-check/src/exec/shell.rs:187","kind":"local"}])
# a25
add_to("user record paths",
 F("DUP","state-cache","crates/forge-app/src/hook/scope.rs:125",["crates/forge-app/src/hook/runtime/planning.rs:170","crates/forge-app/src/hook/runtime/mod.rs:475","crates/forge-app/src/hook/runtime/mod.rs:472","crates/forge-apply/src/place.rs:203"],
   "The user record's path (Claude's configuration directory joined with USER_RECORD) is built by hand three times in the session (scope, planning, the internal-path check), and the shared record's path again in runtime/mod.rs, instead of asking forge-apply's Bases::shared_record. scope.rs then takes 'applied' from the files' existence.",
   "scope.rs:125 `Some(d) if d.join(USER_RECORD).is_file() => Applied::Yes`; planning.rs:170 `config.join(USER_RECORD)`; runtime/mod.rs:472 `records.push(p.root.join(forge_apply::place::SHARED_RECORD))`, :475 `records.push(c.join(forge_apply::place::USER_RECORD))`; place.rs:203 `Level::User => self.base.join(USER_RECORD)`",
   "drift","","value-flow",["final/sweep-r2-0:F25"]),
 impls=[{"at":"crates/forge-app/src/hook/scope.rs:125","kind":"copy","same_as":"crates/forge-apply/src/place.rs:203"},
        {"at":"crates/forge-app/src/hook/runtime/planning.rs:170","kind":"copy","same_as":"crates/forge-apply/src/place.rs:203"},
        {"at":"crates/forge-app/src/hook/runtime/mod.rs:475","kind":"copy","same_as":"crates/forge-apply/src/place.rs:203"},
        {"at":"crates/forge-apply/src/place.rs:203","kind":"owner"}])
# a28
add_to("release mirror configuration",
 F("ERR","tool-resolution-provision","crates/forge-core/src/world/http.rs:167",["crates/forge-core/src/world/http.rs:24","crates/forge-core/src/world/http.rs:85","spec/12-distribution.md:129"],
   "A refused mirror (and HttpError::Insecure) says 'only https:// URLs are allowed', but transport() also accepts plain http:// to the loopback host (12.54), so the message misstates the rule the person must follow.",
   "http.rs:167 `return Err(why(format!(\"names the mirror {mirror}: only https:// URLs are allowed\")))`; http.rs:24 `#[error(\"refused to download {0}: only https:// URLs are allowed\")]`; http.rs:94 `matches!(host, \"localhost\" | \"127.0.0.1\" | \"::1\").then_some(Transport::Loopback)`",
   "smell","downloads.yaml `mirror: http://mirror.lan`: refused with 'only https:// URLs are allowed', though `mirror: http://localhost:8080` is accepted.",
   "value-flow",["final/sweep-r2-0:F28"]))
# b35 + c09
add_to("JSON template filled",
 F("DUP","servers","crates/forge-tools/src/served.rs:247",["crates/forge-services/src/types/config.rs:200","crates/forge-services/src/types/config.rs:230","crates/forge-core/src/template.rs:83"],
   "Two recursive walkers fill {name} placeholders in a JSON template, each with its own lone-placeholder test, beside forge_core::template: served.rs (the served operation's output template) and config.rs render (a server's configuration, 06.152). They answer differently: served.rs turns a lone placeholder whose value is a whole number into a number and leaves a missing name as written; config.rs keeps strings and drops the key whose string names a value with none.",
   "served.rs:252 `Some(v) => v.parse::<i64>().map_or(Value::String(v), Value::from)`; config.rs:207 `_ => { missing.set(true); None }` ... `(!missing.get()).then_some(Value::String(text))`; served.rs:250 and config.rs:231 the same `strip_prefix('{').and_then(|s| s.strip_suffix('}')).filter(|n| !n.contains(['{', '}']))`",
   "drift","template `{\"n\": \"{port}\"}` with port `8080`: served.rs gives the number 8080, config.rs the string \"8080\"; a template naming an unknown value: served.rs keeps `{x}`, config.rs leaves the key out.",
   "G1",["final/sweep-r2-1:C35","final/sweep-r2-2:F9"]),
 impls=[{"at":"crates/forge-services/src/types/config.rs:200","kind":"local"}],
 diffs=[{"input":"`{\"n\": \"{port}\"}` with port 8080","answers":["crates/forge-tools/src/served.rs:247: number 8080","crates/forge-services/src/types/config.rs:200: string \"8080\""]},
        {"input":"a string naming a value that has none","answers":["served.rs:247: placeholder kept as written","config.rs:200: the key is left out"]}])

with open(LP,'w') as o:
    for r in L: o.write(json.dumps(r,ensure_ascii=False)+'\n')
with open('../fresh-r2.jsonl','w') as o:
    for f in fresh: o.write(json.dumps(f,ensure_ascii=False)+'\n')
print(len(L),len(fresh))
