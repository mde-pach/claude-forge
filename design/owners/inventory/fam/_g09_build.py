import json,re,collections
exec(open('_g09_multi.py').read())
rows=json.load(open("_g09_allrows.json")); fs=json.load(open("_g09_allfinds.json"))
fams={"ecosystems","extensions","sdk","cli-composition","other"}
def loc(s):
    mm=re.match(r'((?:crates|spec|docs|packs)/[^:\s]+|install\.sh)(?::(\d+))?',s or '')
    return (mm.group(1), int(mm.group(2)) if mm.group(2) else None) if mm else (s,None)
F=[]
def add(code,at,others,what,evidence,severity,input_,src):
    F.append(dict(code=code,at=at,others=list(others or []),what=what,evidence=evidence or "",severity=severity or "smell",input=input_ or "",_src=src))
for f in fs:
    if f.get('family') in fams:
        at=f.get('at') or f"{f.get('file')}:{f.get('line')}"
        add(f['code'],at,f.get('others'),f.get('what'),f.get('evidence'),f.get('severity'),f.get('input'),f['_src'])
items={r['item'] for r in rows if r.get('family')=='spec' and r.get('topic') in fams}
for f in fs:
    if f.get('family')!='spec': continue
    txt=(f.get('at') or '')+' '+' '.join(f.get('others') or [])
    if any(re.search(r'(?<![\d.])'+re.escape(i)+r'(?![\d])',txt) for i in items):
        add(f['code'],f['at'],f.get('others'),f['what'],f.get('evidence'),f.get('severity'),f.get('input'),f['_src'])
NEW=[
 ("DOC","crates/forge-launcher/src/command.rs:41",["spec/11-outputs-and-cli.md:159","crates/forge-launcher/src/command.rs:12"],"The launcher exempts `serve` from launching (Command::Exempt), while spec 11.35 says every command runs the version launcher, `serve` included, except exec, internal and types.","Some(\"exec\" | \"internal\" | \"serve\" | \"types\" | \"self\") => Command::Exempt,","defect","a project whose forge.lock pins another release, cached: `forge serve types` runs the installed binary instead of exec'ing the pinned one"),
 ("DR8","crates/forge-check/src/run/unit_data.rs:49",["crates/forge-app/src/pipeline.rs:324","crates/forge-model/src/deps.rs:38","crates/forge-extensions/src/typescript/test_runners/mod.rs:214"],"UnitRequest.dependencies carries each version as forge-model DepVersion's Display text (prose 'an unreadable version' for an unreadable one) and pack code re-parses it as a range (test_runners version: DepVersion::npm_lowest(v)). Processes exchange typed JSON (DR8); forge-sdk's DepVersion already serialises (null when unknown).","deps.iter().map(|(n, d)| (n.clone(), d.version.to_string()))","drift","dependency declared `workspace:*`: request value \"an unreadable version\"; npm_lowest of it is Unknown only because the prose fails to parse"),
 ("DOC","crates/forge-extensions/src/support/mod.rs:282",["crates/forge-sdk/src/action.rs:297"],"Setup::dependencies says 'version as written'; the request holds the engine's resolved version (locked, else the lowest a range allows) rendered as text.","/// The unit's dependencies of `ecosystem`: name (normalised) → version as written","smell","package.json `\"vitest\": \"^1.2.0\"` with no lock: Setup::dependencies gives \"1.2.0\", not \"^1.2.0\""),
 ("DUP","crates/forge-extensions/src/terraform/tflint.rs:104",["crates/forge-extensions/src/openapi/specs.rs:98","crates/forge-extensions/src/kubernetes/manifests.rs:69"],"A reader finding becomes a candidate three ways: without a file, openapi-specs and kube-manifests place it at Location::File{file: \"\"} while tflint uses Nowhere; tflint drops the code; kube-manifests drops the line.","call.at_line(f.file.as_deref().unwrap_or_default(), …)  vs  None => candidate(Location::Nowhere(..), …)","defect","an openapi lint finding whose reader yields no file: candidate about file \"\" (attributed to no changed file, path empty in the report) where tflint would say it nowhere"),
 ("DUP","crates/forge-extensions/src/python/condor.rs:278",["crates/forge-model/src/files.rs:15"],"condor excludes .git, .claude/worktrees and .forge; the engine's never-sources are .forge, .git and all of .claude (03.52).","anchored(\".git\") … anchored(\".claude/worktrees\") … anchored(\".forge\")","defect","`.claude/hooks/check.py` holding an unused import: condor reports it although the engine never treats .claude files as project sources"),
 ("DUP","crates/forge-check/src/exec/files/related.rs:44",["crates/forge-extensions/src/support/text.rs:11"],"Whole-word test of a name decided twice with different identifier characters: extensions count `$` as a word character, forge-check does not.","let word = |c: char| c.is_ascii_alphanumeric() || c == '_';  vs  c.is_ascii_alphanumeric() || c == '_' || c == '$'","drift","name `x` in text `$x`: whole word for forge-check related, not for extensions"),
 ("DUP","crates/forge-check/src/change.rs:147",["crates/forge-check/src/functions/mod.rs:129","crates/forge-ecosystems/src/lsp.rs:254","crates/forge-check/src/exec/pattern.rs:173","crates/forge-check/src/exec/astgrep.rs:147"],"A file's text read lossily is written five times; two skip binary files, three do not; all turn a read error into None.","std::fs::read(path).ok().map(|b| String::from_utf8_lossy(&b).into_owned())","drift","a binary file in a changed set: grep/ast-grep enforcements skip it; Coverage::text_at_base and engine functions read it as replacement-character text"),
 ("DUP","crates/forge-check/src/functions/mod.rs:94",["crates/forge-sdk/src/files.rs:47"],"Moments::now_path joins any path to the unit directory; the SDK's FileView refuses absolute paths and `..` (SdkError::Escapes). Engine functions can read outside the unit where extensions cannot.","self.request.unit_dir().join(path)","drift","an engine function given path `../other/package.json`: read; the same path through Call::read: Escapes error"),
 ("DEAD","crates/forge-app/src/apply/ask.rs:60",["crates/forge-launcher/src/lib.rs:175"],"upgrade_refusal re-decides the launcher's refusal; every non-user `apply --upgrade` passes the launcher first, which already refused a newer pin, so this copy only fires when the two read different lock files.","if pinned.version().cmp(installed.version()) == Ordering::Greater {","smell",""),
 ("DUP","crates/forge-extensions/src/docker/compose/services.rs:123",["crates/forge-ecosystems/src/typescript/mod.rs:36"],"is_testcontainers re-implements the `@scope/*` wildcard of the scoped names code and compares `declares` unnormalised.","Some(prefix) if prefix.ends_with('/') => name.starts_with(prefix)","drift",""),
 ("DUP","crates/forge-extensions/src/typescript/test_runners/mod.rs:205",["crates/forge-packs/src/model/environment.rs:25","crates/forge-app/src/servers.rs:372","crates/forge-app/src/wiring.rs:121"],"The version of an installed npm package is read from node_modules/<name>/package.json by path literal in pack code, beside the ecosystem's `installed` data (manifest, name and version keys) that Installed::version reads.","setup.read(&format!(\"node_modules/{name}/package.json\"))","drift","a project whose packages are installed elsewhere (pnpm's virtual store, a hoisted workspace root): the engine's package_dir finds them, test_runners falls back to the declared lowest"),
]
for n in NEW: add(*n,src="merge")
# rule tags of selected rows not covered
sel=[r for r in rows if r.get('family') in fams and r.get('file')]
def covered(code,file,line):
    for f in F:
        p,l=loc(f['at'])
        if f['code']==code and p==file and (l is None or line is None or abs(l-line)<=12): return True
        if f['code']==code and any(loc(o)==(file,line) for o in f['others']): return True
    return False
for r in sel:
    for c in (r.get('rules') or []):
        if c=='DUP': continue
        if not covered(c,r['file'],r.get('line')):
            add(c,f"{r['file']}:{r.get('line')}",r.get('same_as'),f"{r['concept']}: {r.get('note','')}".strip(': '),"(reader tag on "+(r.get('label') or '')+")","smell","",src=r['_src']+"#row")
# a DUP finding for every multi concept not already covered by one
for c in M:
    impls=[loc(i.split(' ')[0]) for i in c['implementations']]
    hit=False
    for f in F:
        if f['code']!='DUP': continue
        pts=[loc(f['at'])]+[loc(o) for o in f['others']]
        if sum(1 for p in pts if p in impls)>=2: hit=True;break
    if not hit:
        sev=c['_sev']
        if all('same' in d or 'agree' in d for d in c['differences']): sev='drift' if sev!='defect' else sev
        first=c['implementations'][0].split(' ')[0]
        others=[i.split(' ')[0] for i in c['implementations'][1:]]
        inp=next((d for d in c['differences'] if ':' in d and 'same' not in d[:12]),"")
        add('DUP',first,others,f"{c['concept']}: decided in {len(c['implementations'])} places; owner should be {c['owner_should']}.", "; ".join(c['differences'])[:400], sev, inp if sev=='defect' else "", "merge-multi")
# multi defects: covering DUP findings become defects with an input
for c in M:
    if c['_sev']!='defect': continue
    impls=[loc(i.split(' ')[0]) for i in c['implementations']]
    inp=next((d for d in c['differences'] if ':' in d),"")
    for f in F:
        if f['code']!='DUP': continue
        pts=[loc(f['at'])]+[loc(o) for o in f['others']]
        if sum(1 for p in pts if p in impls)>=2:
            f['severity']='defect'
            if not f['input']: f['input']=inp
# dedupe
out=[]
rank={'defect':0,'drift':1,'smell':2}
for f in F:
    p,l=loc(f['at'])
    dup=None
    for g in out:
        q,k=loc(g['at'])
        if g['code']==f['code'] and p==q and ((l is None and k is None and g['at']==f['at']) or (l is not None and k is not None and abs(l-k)<=3)):
            dup=g;break
    if dup:
        dup['others']=sorted(set(dup['others'])|set(f['others'])-{dup['at']})
        if f['what'] and f['what'] not in dup['what'] and len(dup['what'])<1500: dup['what']+=" | "+f['what']
        if not dup['input'] and f['input']: dup['input']=f['input']
        if rank.get(f['severity'],3)<rank.get(dup['severity'],3): dup['severity']=f['severity']
    else: out.append(dict(f))
for f in out: f.pop('_src',None)
print(len(F),len(out),collections.Counter(f['code'] for f in out),collections.Counter(f['severity'] for f in out))
# concepts
inmulti=set()
for c in M:
    for i in c['implementations']:
        inmulti.add(loc(i.split(' ')[0]))
singles=collections.OrderedDict()
for r in sel:
    if (r['file'],r.get('line')) in inmulti: continue
    singles.setdefault(r['concept'].lower(),[]).append(f"{r['file']}:{r.get('line')} {r.get('label') or ''} ({r.get('kind')})")
spec=collections.OrderedDict()
for r in rows:
    if r.get('family')=='spec' and r.get('topic') in fams:
        spec.setdefault(r['concept'].lower(),[]).append(f"spec {r['item']}")
multi=[{k:v for k,v in c.items() if not k.startswith('_')} for c in M]
concepts=[{"concept":c['concept'],"implementations":c['implementations'],"multi":True,"owner_should":c['owner_should']} for c in M]
concepts+=[{"concept":k,"implementations":v,"multi":False} for k,v in singles.items()]
concepts+=[{"concept":"spec: "+k,"implementations":v,"multi":False} for k,v in spec.items()]
rows_read=len(sel)+sum(1 for r in rows if r.get('family')=='spec' and r.get('topic') in fams)+161
order={'defect':0,'drift':1,'smell':2}
out.sort(key=lambda f:(f['code'],order.get(f['severity'],3),f['at']))
res=dict(group="g09-code-cli",families=sorted(fams),rows_read=rows_read,concepts_total=len(concepts),concepts=concepts,multi=multi,findings=out,rule_findings=len(out))
json.dump(res,open('g09-code-cli.json','w'),indent=1,ensure_ascii=False)
# md
def esc(s): return str(s).replace('|','\\|').replace('\n',' ')
L=["# g09-code-cli: ecosystems, extensions, sdk, cli-composition, other","",f"Rows read: {rows_read} (1047 rows of these families incl. 81 spec rows, plus 161 related rows of other families). Concepts: {len(concepts)} ({len(M)} with more than one implementation or no owner). Rule findings after merge: {len(out)}.","","## Concepts with more than one implementation","","| # | Concept | Owner now | Owner should | Implementations | Differences (input → answers) | Make the owner the only door |","|---|---|---|---|---|---|---|"]
for i,c in enumerate(M,1):
    L.append(f"| {i} | {esc(c['concept'])} | {esc(c['owner_now'])} | {esc(c['owner_should'])} | {'<br>'.join(esc(x) for x in c['implementations'])} | {'<br>'.join(esc(x) for x in c['differences'])} | {esc(c['enforce'])} |")
L+=["","## Findings by code",""]
by=collections.defaultdict(list)
for f in out: by[f['code']].append(f)
for code in sorted(by):
    L+=[f"### {code} ({len(by[code])})","","| Severity | At | Others | What | Input |","|---|---|---|---|---|"]
    for f in by[code]:
        L.append(f"| {f['severity']} | {esc(f['at'])} | {esc(', '.join(f['others'][:6]))}{' …' if len(f['others'])>6 else ''} | {esc(f['what'][:600])} | {esc(f['input'][:300])} |")
    L.append("")
open('g09-code-cli.md','w').write("\n".join(L))
ret=dict(group="g09-code-cli",rows_read=rows_read,concepts_total=len(concepts),multi=multi,rule_findings=len(out),defects=[f"{f['code']} {f['at']}: {f['what'][:220]} — input: {f['input'][:200]}" for f in out if f['severity']=='defect'])
json.dump(ret,open('_g09_return.json','w'),indent=1,ensure_ascii=False)
print(len(concepts),len(M),len(ret['defects']))
