import json,sys
sys.path.insert(0,'.')
from fns import F
from typs import T
from rest import L
from findings import FD
INV='/private/tmp/claude-503/s/086674814698/scratchpad/inv/'
REPO='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/'
def src(path,line):
    try: return open(REPO+path).read().split('\n')[int(line)-1].strip()
    except Exception: return ''
items=[];rows=[]
# (a) fns
for l in open(INV+'_fn_unlisted.txt'):
    l=l.rstrip('\n')
    if not l: continue
    path,line,_=l.split(':',2)
    key=f'{path}:{line}'
    c,fam,kind,same,verdict,why=F[key]
    items.append({"item":key,"verdict":verdict,"why":why,"evidence":f"{key} `{src(path,line)}`"})
    rows.append({"id":key.split('/')[-1]+" "+l.split('fn ',1)[1].split('(')[0],"file":path,"line":int(line),"concept":c,"family":fam,"kind":kind,"same_as":same,"note":why})
# (c) types
seen=set()
for f in __import__('glob').glob(INV+'p1/*.jsonl'):
    if f.endswith('findings.jsonl'): continue
    for l in open(f):
        try: d=json.loads(l)
        except: continue
        for k in ('type','id'):
            if k in d and 'file' in d: seen.add((d[k],d['file']))
tlist=[]
for l in open(INV+'conv/types.tsv'):
    n,k,loc=l.rstrip('\n').split('\t'); p,ln=loc.rsplit(':',1)
    if (n,p) not in seen: tlist.append((n,k,p,ln))
assert len(tlist)==53, len(tlist)
for n,k,p,ln in tlist:
    c,fam,kind,same,verdict,why=T[(n,f'{p}:{ln}')]
    key=f'type {n} {p}:{ln}'
    items.append({"item":key,"verdict":verdict,"why":why,"evidence":f"{p}:{ln} `{src(p,ln)}`"})
    rows.append({"type":n,"file":p,"line":int(ln),"concept":c,"family":fam,"kind":kind,"same_as":same,"note":why})
# (d)(e)
for p,(c,fam,kind,same,verdict,why) in L.items():
    items.append({"item":p,"verdict":verdict,"why":why,"evidence":f"{p}:1 `{src(p,1)}`"})
    rows.append({"file":p,"concept":c,"family":fam,"kind":kind,"same_as":same,"note":why})
o=INV+'close/'
with open(o+'c06-items.items.jsonl','w') as f:
    for i in items: f.write(json.dumps(i)+'\n')
with open(o+'c06-items.rows.jsonl','w') as f:
    for r in rows: f.write(json.dumps(r)+'\n')
with open(o+'c06-items.findings.jsonl','w') as f:
    for x in FD: f.write(json.dumps(x)+'\n')
print(len(items),len(rows),len(FD))
