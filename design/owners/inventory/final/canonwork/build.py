exec(open('load.py').read())
import sys
canons=set(cg)
par={}
def f(x):
  while par.get(x,x)!=x: x=par[x]
  return x
def u(a,b):
  a,b=f(a),f(b)
  if a!=b: par[a]=b
label={}  # root -> preferred global name
missing=[]
merges=[]
for l in open('merges.txt'):
  if '::' not in l: continue
  g,ms=l.split('::',1); g=g.strip(); ms=[m.strip() for m in ms.split('||')]
  ok=[m for m in ms if m in canons]; missing+= [m for m in ms if m not in canons]
  if g in canons and g not in ok:
    print('COLLIDE',g,'|',ms); ok.append(g)
  merges.append((g,ok))
  for m in ok[1:]: u(ok[0],m)
# auto: case-insensitive / spec prefix
def key(c): return re.sub(r'^(spec:\s*|the\s+)','',c.strip(),flags=re.I).lower()
by=collections.defaultdict(list)
for c in canons: by[key(c)].append(c)
auto=0
for k,v in by.items():
  for x in v[1:]:
    if f(x)!=f(v[0]): auto+=1
    u(v[0],x)
print('missing',len(missing),missing[:40]); print('auto case merges',auto)
comp=collections.defaultdict(set)
for c in canons: comp[f(c)].add(c)
gname={}
rowsof=collections.Counter(); 
for g,r,c,d in rows: rowsof[c]+=1
for g,ok in merges:
  gname[f(ok[0])]=g
for root,members in comp.items():
  if root not in gname:
    gname[root]=max(members,key=lambda m:(rowsof[m], m[:1].isupper()==False, -len(m)))
# check global name uniqueness
cnt=collections.Counter(gname[f(c)] for c in comp)
dups=[k for k,v in collections.Counter(gname.values()).items() if v>1]
print('dup global names',dups)
glob_of=lambda c: gname[f(c)]
# definitions & homes
gdef={}; grows=collections.defaultdict(collections.Counter)
for root,members in comp.items():
  G=gname[root]
  best=G if G in members else max(members,key=lambda m:rowsof[m])
  gdef[G]=cdef[best]
# raw resolution
rawc=collections.defaultdict(collections.Counter)
for g,r,c,d in rows: rawc[r][glob_of(c)]+=1
grow=collections.Counter()
for g,r,c,d in rows: grow[glob_of(c)]+=1
rawg={}
for r,cs in rawc.items():
  low={x.lower():x for x in cs}
  if r.lower() in low: rawg[r]=low[r.lower()]
  else: rawg[r]=max(cs,key=lambda x:(cs[x],grow[x],x))
usedg=collections.Counter(rawg.values())
for root in comp:
  G=gname[root]
  if usedg[G]: continue
  cands=[r for r in rawc if G in rawc[r]]
  cands=sorted(cands,key=lambda r:(-usedg[rawg[r]],r))
  for r in cands:
    if usedg[rawg[r]]>1:
      usedg[rawg[r]]-=1; rawg[r]=G; usedg[G]+=1; print('reassigned',repr(r),'->',G); break
  else: print('LOST',G,cands)
for g,r,c,d in rows: grows[rawg[r]][g]+=1
OVR={'shell quoting of a word':'g01','sha256 checksum':'g01','lock file opened for a lock':'g01'}
home={}
for G,cn in grows.items():
  prod={k:v for k,v in cn.items() if k not in ('g10','g11','g12')}
  pool=prod or cn
  home[G]=OVR.get(G) or max(sorted(pool),key=lambda k:pool[k])
with open('../canon.tsv','w') as o:
  for r in sorted(rawg):
    G=rawg[r]; o.write(f"{r}\t{G}\t{home[G]}\t{gdef[G]}\n")
import json
json.dump({'comp':{gname[k]:sorted(v) for k,v in comp.items()},'grows':{k:dict(v) for k,v in grows.items()}},open('result.json','w'))
print('raw',len(rawg),'groupcanon',len(canons),'global (raw-used)',len(set(rawg.values())),'components',len(comp))
