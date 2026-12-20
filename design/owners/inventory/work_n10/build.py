import json,re,collections,sys
sys.path.insert(0,'.')
from clusters import C
raw=json.load(open('raw.json'))
names=sorted(raw)
titles=json.load(open('spec_titles.json'))
# locations
import glob
loc=collections.defaultdict(list)
for b in re.split(r'\n(?=\S)',open('loc_other.txt').read()):
    ls=b.split('\n'); loc[ls[0]]=[l.strip() for l in ls[1:] if l.strip()]
low=collections.defaultdict(list)
for n in names: low[n.lower()].append(n)
m={}; defs={}
seen={}
for canon,d,raws in C:
    if canon in defs: print('DUPCANON',canon)
    defs[canon]=d
    for r in raws:
        k=r.lower()
        if k not in low: print('MISSING',r); continue
        if k in seen and seen[k]!=canon: print('TWICE',r,seen[k],canon)
        seen[k]=canon
        for n in low[k]: m[n]=canon
def spec_id(n):
    mm=re.match(r'^test of spec (\d\d\.\d+)$',n)
    if mm: return mm.group(1),None
    mm=re.match(r'^(\d\d\.\d+)(?:\.[a-z]|[a-z])?(?:/\d\d\.\d+)?(:?)(?:\s+(?:([a-z])\s+)?(.*))?$',n)
    if mm and not re.match(r'^\d\d\.\d+\s*[–]',n) and not re.match(r'^\d\d\.\d+\s*-\d',n):
        return mm.group(1),mm.group(4)
    mm=re.match(r'^03 environment: ',n)
    if mm: return '06.151',n.split(': ',1)[1]
    return None,None
spec_title=collections.defaultdict(list)
rest=[]
for n in names:
    if n in m: continue
    sid,title=spec_id(n)
    if sid:
        m[n]='test of spec '+sid
        if title: spec_title[sid].append(title)
    else: rest.append(n)
for n in names:
    if m.get(n,'').startswith('test of spec '):
        sid=m[n][13:]
        if m[n] not in defs:
            t=titles.get(sid) or (spec_title[sid][0] if spec_title[sid] else '')
            defs[m[n]]=f"the test(s) holding spec item {sid}: {t}".strip().rstrip(':')
# singletons by case
for k,vs in low.items():
    left=[v for v in vs if v not in m]
    if not left: continue
    canon=sorted(left,key=lambda v:(v==v.lower(),v))[0]  # prefer the cased one
    for v in left: m[v]=canon
    if canon not in defs:
        l=next((loc[v] for v in vs if loc.get(v)),[])
        where='; '.join(x[:90] for x in l[:2])
        if re.match(r'^\d\d[ .]',canon) and '–' in canon or re.match(r'^\d\d "',canon) or canon.startswith('Spec chapter'):
            defs[canon]='test module covering: '+canon[:140]
        else:
            defs[canon]=(canon[:140]+(' — at '+where if where else ''))
with open('../final/names-g10-tests.tsv','w') as o:
    for n in names:
        o.write(f"{n}\t{m[n]}\t{defs[m[n]]}\n".replace('\r',' '))
print(len(names),len(set(m.values())))
