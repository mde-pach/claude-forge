import json,collections,re,os
exec(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/c08/final.py').read().split("out=[];vis")[0])
F=json.load(open(D+'/visF.json'))
def doc(f,l):
    L=open(f).read().splitlines(); i=l-2; ds=[]
    while i>=0 and (L[i].strip().startswith('///') or L[i].strip().startswith('#[')):
        if L[i].strip().startswith('///'): ds.insert(0,L[i].strip()[3:].strip())
        i-=1
    return ' '.join(ds)[:110]
# NAME
groups=collections.defaultdict(lambda: collections.defaultdict(list))
for it in items:
    if it['kind'] in ('mod','use-glob'): continue
    groups[it['name']][origin(it)].append(it)
renames=collections.defaultdict(list)
for root,ds,fs in os.walk('crates'):
    for fn in fs:
        if fn.endswith('.rs'):
            p=os.path.join(root,fn)
            for i,line in enumerate(open(p),1):
                for m in re.finditer(r'\b([A-Z]\w*) as ([A-Z]\w*)\b',line):
                    renames[m.group(1)].append(f"{p}:{i} `{m.group(0)}`")
FAMN=dict(FAM)
for n,g in sorted(groups.items()):
    if len(g)<2 or len(set(o[0] for o in g))<2: continue
    defs=[]
    for o,L in g.items():
        d=[i for i in L if i['kind']!='use']
        ref=d[0] if d else L[0]
        paths=sorted(set(path(i) for i in L))
        defs.append((o,ref,paths))
    defs.sort(key=lambda x:x[0])
    desc='; '.join(f"{'/'.join(p)} ({r['kind'] if r['kind']!='use' else 'outside the public modules'}, {r['file']}:{r['line']}{': '+doc(r['file'],r['line']) if doc(r['file'],r['line']) else ''})" for o,r,p in defs)
    rn=renames.get(n,[])
    what=f"{len(set(o[0] for o,_,_ in defs))} crates export different items named `{n}`: {desc}."
    if rn: what+=f" Importers already rename to tell them apart: {', '.join(rn[:5])}."
    fam=FAMN[defs[0][1]['crate']] if defs[0][1]['crate'] in FAMN else 'other'
    F.append(dict(code='NAME',family=fam,concept=f"name `{n}` across crates",at=f"{defs[0][1]['file']}:{defs[0][1]['line']}",others=[f"{r['file']}:{r['line']}" for o,r,p in defs[1:]],what=what,evidence=defs[0][1]['text'][:200],severity='smell',input='',verdict='confirmed',gap='G8'))
# dual path
dual=json.load(open(D+'/dual.json'))
for c,L in sorted(dual.items()):
    split=[(items[a],items[o],x,y) for a,o,x,y in L if x and y]
    allp=[(items[a],items[o]) for a,o,x,y in L]
    what=(f"{len(L)} item(s) of {cr(c)} are public at two paths, the crate-root `pub use` and their `pub mod`: "
          +', '.join(f"{cr(c)}::{a['name']} = {path(o)}" for a,o in allp)+".")
    if split: what+=" Other crates already import these by both paths: "+', '.join(f"{a['name']} ({x} file(s) by root, {y} by module)" for a,o,x,y in split)+"."
    what+=" One path per item: make the module private (or drop the re-export)."
    F.append(dict(code='VIS',family=FAM[c],concept=f"public path of an item of {c}",at=f"{allp[0][0]['file']}:{allp[0][0]['line']}",others=sorted(set(f"{o['file']}:{o['line']}" for a,o in allp))[:40],what=what,evidence=allp[0][0]['text'][:200],severity='smell',input='',verdict='confirmed',gap='G8'))
# DEAD includes_of
F.append(dict(code='DEAD',family='documents-config',concept='include paths a project config names',at='crates/forge-tools/src/config/mod.rs:588',others=[],what='forge_tools::config::includes_of is pub and called by nothing in the workspace (no caller in any crate, tests or bins; the only other `includes_of` is the unrelated private method crates/forge-apply/src/diff/includes.rs:33). Its doc names "the audit\'s reading of the config", which no longer calls it.',evidence='pub fn includes_of(spec: &Tool, found: &FoundConfig, text: &str) -> Vec<String> {',severity='smell',input='',verdict='confirmed',gap='G8'))
with open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/c08-api.findings.jsonl','w') as fh:
    for x in F: fh.write(json.dumps(x)+'\n')
print(collections.Counter(x['code'] for x in F))
# rows for lib.rs with no rows
rows=[]
for c in ['forge-app','forge-apply','forge-capabilities','forge-check','forge-guard','forge-model','forge-packs','forge-sdk','forge-services','forge-tools']:
    L=[i for i in items if i['crate']==c and i['mod']==[]]
    nu=sum(1 for i in L if i['kind']=='use'); nm=sum(1 for i in L if i['kind']=='mod')
    rows.append(dict(file=f'crates/{c}/src/lib.rs',line=1,label=f'{cr(c)} crate root',concept=f'public surface of {c}',family=FAM[c],kind='glue',same_as=[],rules=['VIS'],note=f'{nm} pub mod, {nu} root pub use names; verdict per item in close/c08-api.items.jsonl'))
rows.append(dict(file='crates/forge-apply/src/edit/mod.rs',line=5,label='forge_apply::edit',concept='public surface of forge-apply edits',family='apply-writing',kind='glue',same_as=[],rules=['VIS'],note='only `pub mod block`; no other crate names forge_apply::edit::block (VIS in c08 findings)'))
with open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/close/c08-api.rows.jsonl','w') as fh:
    for r in rows: fh.write(json.dumps(r)+'\n')
