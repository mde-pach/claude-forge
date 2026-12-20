import json,glob,collections,re,os
B='/private/tmp/claude-503/s/086674814698/scratchpad/inv/'
def jl(f):
    out=[]
    for l in open(f):
        if not l.strip(): out.append(None); continue
        try: out.append(json.loads(l))
        except: out.append(None)
    return out
# sources: key -> dict(kind, file, idx0, obj)
SRC={}
def add(key,kind,obj,**kw):
    SRC[key]=dict(kind=kind,obj=obj,**kw)
for f in sorted(glob.glob(B+'p1/*.findings.jsonl')):
    tag='p1/'+os.path.basename(f)[:-len('.findings.jsonl')]
    for i,r in enumerate(jl(f)):
        if isinstance(r,dict): add('%s#%d'%(tag,i),'p1',r)
for f in sorted(glob.glob(B+'close/*.findings.jsonl')):
    tag='close/'+os.path.basename(f)[:-len('.findings.jsonl')]
    for i,r in enumerate(jl(f)):
        if isinstance(r,dict): add('%s#%d'%(tag,i),'close',r)
for f in sorted(glob.glob(B+'fam/g*.json')):
    g=os.path.basename(f).split('-')[0]
    for i,r in enumerate(json.load(open(f)).get('findings',[])): add('fam/%s:F%d'%(g,i),'fam',r)
for f in sorted(glob.glob(B+'ver/g*.json')):
    g=os.path.basename(f).split('-')[0]
    for i,r in enumerate(json.load(open(f)).get('missed',[])): add('ver/%s:missed%d'%(g,i),'vermissed',r)
for f in sorted(glob.glob(B+'close/*.ver.json')):
    tag='close/'+os.path.basename(f)[:-len('.ver.json')]
    for i,r in enumerate(json.load(open(f)).get('missed',[])): add('%s:missed%d'%(tag,i),'closemissed',r)
for f in sorted(glob.glob(B+'conv/fresh-r*.json')):
    tag='conv/'+os.path.basename(f)[:-5]
    for i,r in enumerate(json.load(open(f))['fresh']): add('%s:%d'%(tag,i),'fresh',r)
def load_ledger():
    recs=[]
    for f in sorted(glob.glob(B+'final/ledger-g*.jsonl')):
        if 'orphans' in f: continue
        for r in jl(f):
            if r: recs.append(r)
    orph=[]
    for f in sorted(glob.glob(B+'final/ledger-g*.findings-orphans.jsonl')):
        for r in jl(f):
            if r: orph.append((os.path.basename(f),r))
    return recs,orph
