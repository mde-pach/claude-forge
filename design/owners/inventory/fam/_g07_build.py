import json,re,collections
exec(open('_g07_multi.py').read())
rows=json.load(open('_g07_rows.json'))          # selected code rows (family + extras)
spec=json.load(open('_g07_spec.json'))
fs=json.load(open('_g07_finds.json'))
fams={'guard-commands','hooks-session','capabilities'}
dom=re.compile(r'crates/forge-guard/|crates/forge-capabilities/|forge-app/src/host/|forge-app/src/hook/decide/|forge-app/src/hook/(event|mod|scope|review|response|error|budgets)\.rs|forge-app/src/hook/runtime/(mod|planning|effects)\.rs|forge-app/src/pack/policy\.rs|forge-app/src/(activate|capability|catalogue|check)\.rs|forge-tests/src/(session|selector)\.rs|forge-packs/src/load/items/policy\.rs|forge-packs/src/model/(command|guard)\.rs|forge-packs/src/load/migrations\.rs|forge-check/src/exec/records\.rs')
def loc(s):
    m_=re.match(r'([A-Za-z0-9_./\-]+\.(?:rs|md|toml|yaml|py))(?::(\d+))?',s or '')
    return (m_.group(1), int(m_.group(2)) if m_.group(2) else None) if m_ else (s,None)
F=[]
def add(code,at,others,what,evidence,severity,input_,src):
    F.append(dict(code=code,at=at,others=list(others or []),what=what,evidence=evidence or "",severity=severity or "smell",input=input_ or "",_src=src))
for f in fs:
    at=f.get('at') or f"{f.get('file')}:{f.get('line')}"
    if f['_why']=='fam' or dom.search(at):
        add({'DOCDRIFT':'DOC'}.get(f['code'],f['code']),at,f.get('others') or f.get('same_as'),f.get('what') or f.get('summary'),f.get('evidence'),f.get('severity'),f.get('input'),f"find#{f['_i']}")
NEW=[
 ("DUP","crates/forge-app/src/pack/policy.rs:149",["crates/forge-app/src/hook/decide/pre.rs:117","crates/forge-guard/src/permission.rs:133","crates/forge-guard/src/guard.rs:262"],
  "A file tool called without a path is Act::Files(tool, []) in the session and Act::Other(None) in forge pack test. permission_holds's Files arm iterates no path, so in a session a path-less Glob/Grep is never covered by any permission rule, while the pack test reaches the (RuleTool::File, PermissionCall::Other) arm and decides it.",
  "session: (Tool::Read { tool, paths }, _) => Act::Files(*tool, paths...) ; pack test: (None, None, Some(ft)) falls to _ => Act::Other(call.path.as_deref())",
  "defect","policy permission {decision: deny, rule: \"Glob\", via: hook}, case calls [{tool: Glob}]: forge pack test says 'decided'; in a session a Glob call with only `pattern` gets no opinion"),
 ("DR5","crates/forge-guard/src/permission.rs:133",["crates/forge-app/src/hook/decide/pre.rs:117"],
  "The (RuleTool::File, PermissionCall::Other) arm ('a file tool called with no path') is unreachable from the hook: forge-app always passes Act::Files for file tools, even with no path. Only forge pack test reaches it, so the documented behaviour exists only in tests.",
  "(RuleTool::File(rt), PermissionCall::Other(tool, _)) => tool.parse::<FileTool>()...",
  "drift",""),
 ("DUP","crates/forge-capabilities/src/gates.rs:51",["crates/forge-app/src/catalogue.rs:26","crates/forge-app/src/capability.rs:54"],
  "Short names are made unique per kind only: a capability and a catalogue with the same last segment both get the short name, and `use <name>` silently resolves to the capability (named_text tries capabilities first).",
  "let unique = caps.iter().filter(|o| o.id.last() == c.id.last()).count() == 1;  (capabilities only) / same over catalogues only",
  "defect","active capability acme/notes and active catalogue other/notes: `claude-forge use notes` prints the capability; the catalogue is reachable only by its full id, though status lists it as `notes`"),
 ("DUP","crates/forge-guard/src/decider/package.rs:57",["crates/forge-check/src/exec/records.rs:155"],
  "forge-check re-derives 'the install changes the project's packages' as !(elsewhere || has(DryRun)); install_at decides DryRun from the subcommand vocabulary only while Install::has reads both the subcommand's and the command model's options.",
  "self.source != Source::DryRun && !self.elsewhere  vs  if inst.elsewhere || inst.has(OptionClass::DryRun) { continue; }",
  "drift","a dry-run option listed in the command model's top-level options only: the package decider treats the install as changing packages, the records grep skips it"),
 ("DUP","crates/forge-app/src/hook/runtime/mod.rs:463",["crates/forge-core/src/world/home.rs:157"],
  "Live::internal tests the PATH and launch roots lexically, then falls to Home::contains which also resolves physically: a launcher dir reached through a symlink is classified Root (refused for reads) instead of PathDir (readable, 09.44).",
  "if path.starts_with(home.path_root()) || path.starts_with(home.launch_root()) { return Internal::PathDir; } ... else if home.contains(path) { Internal::Root }",
  "defect","Read of <link>/launch/ruff/ruff where <link> is a symlink to the Forge cache: refused by the internals refusal; the same Read by the real path is allowed"),
 ("DUP","crates/forge-app/src/hook/decide/pre.rs:54",["crates/forge-guard/src/behaviour.rs:99"],
  "Which words of a simple command name files is decided twice: touched adds writing redirect targets, a behaviour's call matcher files do not.",
  "words.chain(writes)  vs  cmd.words.iter().enumerate().any(|(i, w)| !cmd.positions.contains(&i) && names_file(...))",
  "drift","`echo x > forge.lock`: the internals refusal sees forge.lock; a behaviour counting calls on files [forge.lock] does not"),
 ("DUP","crates/forge-capabilities/src/digest.rs:172",["crates/forge-check/src/exec/records.rs:147","crates/forge-app/src/hook/runtime/mod.rs:253","crates/forge-guard/src/guard.rs:155"],
  "Start{cwd, home} for Line::parse is built by hand in four places with different inputs: records pass home None, the digest parses from the root not the call's cwd, the hook from the scope cwd; Guard::parse exists but only tests and pack test use it.",
  "Start { cwd: places.root.to_path_buf(), home: ... }  /  Start { cwd: asks.cwd.to_path_buf(), home: None }",
  "smell",""),
]
for n in NEW: add(*n,src="merge")
# reader rule tags not covered by a finding at the same place
sel=[r for r in rows if r.get('family') in fams and r.get('file')]
def covered(code,file,line):
    for f in F:
        p,l=loc(f['at'])
        if f['code']==code and p==file and (l is None or line is None or abs(l-line)<=12): return True
        if f['code']==code:
            for o in f['others']:
                q,k=loc(o)
                if q==file and (k is None or line is None or abs(k-line)<=12): return True
    return False
for r in sel:
    for c in (r.get('rules') or []):
        if not covered(c,r['file'],r.get('line')):
            add(c,f"{r['file']}:{r.get('line')}",r.get('same_as'),f"{r['concept']}: {r.get('note','')}".strip(': '),"(reader tag on "+(r.get('label') or 'item')+")","smell","",src=r['_src']+"#row")
# dedupe
rank={'defect':0,'drift':1,'smell':2}
out=[]
for f in F:
    p,l=loc(f['at'])
    dup=None
    for g in out:
        q,k=loc(g['at'])
        same_place = g['code']==f['code'] and p==q and ((l is None and k is None) or (l is not None and k is not None and abs(l-k)<=3))
        crossed = g['code']==f['code'] and any(loc(o)[0]==p and (loc(o)[1] is None or l is None or abs(loc(o)[1]-l)<=3) for o in g['others']) and any(loc(o)[0]==q and (loc(o)[1] is None or k is None or abs(loc(o)[1]-k)<=25) for o in f['others'])
        if same_place or crossed: dup=g;break
    if dup:
        dup['others']=sorted((set(dup['others'])|set(f['others'])|({f['at']} if f['at']!=dup['at'] else set()))-{dup['at']})
        if f['what'] and f['what'] not in dup['what'] and len(dup['what'])<2000: dup['what']+=" | "+f['what']
        if f['input'] and f['input'] not in dup['input']: dup['input']=(dup['input']+" | "+f['input']).strip(' |')
        if not dup['evidence']: dup['evidence']=f['evidence']
        if rank.get(f['severity'],3)<rank.get(dup['severity'],3): dup['severity']=f['severity']
    else: out.append(dict(f))
for f in out: f.pop('_src',None)
# concepts
inmulti=set()
for c in M:
    for i in c['implementations']:
        for mm in re.finditer(r'(crates/[^\s:,]+):(\d+)',i): inmulti.add((mm.group(1),int(mm.group(2))))
singles=collections.OrderedDict()
for r in sel:
    if (r['file'],r.get('line')) in inmulti: continue
    singles.setdefault(r['concept'].lower(),[]).append(f"{r['file']}:{r.get('line')} {r.get('label') or ''} ({r.get('kind')})")
sp=collections.OrderedDict()
for r in spec: sp.setdefault(r['concept'].lower(),[]).append(f"spec {r['item']}")
concepts=[{"concept":c['concept'],"owner_now":c['owner_now'],"owner_should":c['owner_should'],"implementations":c['implementations'],"multi":True,"severity":c['_sev']} for c in M]
concepts+=[{"concept":k,"implementations":v,"multi":False} for k,v in singles.items()]
concepts+=[{"concept":"spec: "+k,"implementations":v,"multi":False} for k,v in sp.items()]
multi=[{k:v for k,v in c.items() if not k.startswith('_')} for c in M]
doc={"group":"g07-session","families":sorted(fams),"rows_read":len(rows)+len(spec),"concepts":concepts,"multi":multi,"findings":out}
json.dump(doc,open('g07-session.json','w'),indent=1)
print(len(rows),len(spec),len(concepts),len(multi),len(out),collections.Counter(f['code'] for f in out),collections.Counter(f['severity'] for f in out))
json.dump({"rows_read":len(rows)+len(spec),"concepts_total":len(concepts),"rule_findings":len(out)},open('_g07_counts.json','w'))
# markdown
def esc(s): return str(s).replace('|','\\|').replace('\n',' ')
L=["# g07-session: guard-commands, hooks-session, capabilities","",f"Rows read: {len(rows)+len(spec)} ({len(rows)} code rows incl. {sum(1 for r in rows if r.get('_extra'))} from other families, {len(spec)} spec rows). Concepts: {len(concepts)}. Concepts with more than one implementation or no owner: {len(multi)}. Rule findings after dedupe: {len(out)}.","",
   "## Concepts with more than one implementation","","| # | Concept | Sev | Owner now | Owner should | Implementations | Differences (input -> answers) | Make the owner the only door |","|---|---|---|---|---|---|---|---|"]
for i,c in enumerate(M,1):
    L.append(f"| {i} | {esc(c['concept'])} | {c['_sev']} | {esc(c['owner_now'])} | {esc(c['owner_should'])} | {esc('<br>'.join(c['implementations']))} | {esc('<br>'.join(c['differences']))} | {esc(c['enforce'])} |")
L+=["","## Findings by code",""]
byc=collections.defaultdict(list)
for f in out: byc[f['code']].append(f)
for code in sorted(byc, key=lambda c:(-len(byc[c]),c)):
    L+=[f"### {code} ({len(byc[code])})","","| At | Severity | What | Input | Others |","|---|---|---|---|---|"]
    for f in sorted(byc[code], key=lambda f:(rank.get(f['severity'],3),f['at'])):
        L.append(f"| {esc(f['at'])} | {f['severity']} | {esc(f['what'][:600])} | {esc(f['input'][:300])} | {esc(', '.join(f['others'][:6]))} |")
    L.append("")
open('g07-session.md','w').write('\n'.join(L))
