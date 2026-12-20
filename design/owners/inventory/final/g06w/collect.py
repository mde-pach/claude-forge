import json,glob,collections,re,os
os.chdir('/private/tmp/claude-503/s/086674814698/scratchpad/inv')
canon={}; gdef={}
for l in open('final/canon.tsv'):
    p=l.rstrip('\n').split('\t')
    canon[p[0]]=(p[1],p[2]); gdef.setdefault(p[1],p[3])
def cmap(c):
    if not isinstance(c,str): return None
    c=c.strip()
    if c in canon: return canon[c]
    c2=re.sub(r'^(spec:\s*)','',c,flags=re.I)
    if c2 in canon: return canon[c2]
    return None
MINE={c for c,(g) in ((v[0],v[1]) for v in canon.values()) if g=='g06'}
def norm(p):
    if not isinstance(p,str): return p
    p=p.replace('/./','/')
    while True:
        q=re.sub(r'[^/]+/\.\./','',p,count=1)
        if q==p: break
        p=q
    return p
def jl(f):
    for i,l in enumerate(open(f),1):
        l=l.strip()
        if not l: continue
        try: r=json.loads(l)
        except: continue
        if isinstance(r,dict): yield i,r
out={'rows':collections.defaultdict(list),'finds':collections.defaultdict(list),'fam':collections.defaultdict(list),'fresh':collections.defaultdict(list),'missed':collections.defaultdict(list)}
unmapped=collections.Counter()
byloc_find={}  # (code,at)->canon concept
for f in sorted(glob.glob('p1/*.jsonl'))+sorted(glob.glob('close/*.rows.jsonl'))+sorted(glob.glob('close/*.findings.jsonl')):
    isf='findings' in f
    b=f.split('/')[-1].replace('.jsonl','')
    pre=f.split('/')[0]
    for i,r in jl(f):
        m=cmap(r.get('concept'))
        if m is None: unmapped[r.get('concept')]+=1; continue
        if isf:
            byloc_find[(r.get('code'),norm(r.get('at')))]=m[0]
        if m[1]!='g06': continue
        if isf:
            if r.get('verdict')=='refuted': continue
            r=dict(r); r['_src']=f"{pre}/{b}:{i}"; r['at']=norm(r.get('at')); r['others']=[norm(x) for x in r.get('others',[]) or []]
            out['finds'][m[0]].append(r)
        else:
            r=dict(r); r['_src']=f"{pre}/{b}:{r.get('id',i)}"; r['file']=norm(r.get('file'))
            out['rows'][m[0]].append(r)
# fam ledgers
famfind_unplaced=[]
for f in sorted(glob.glob('fam/g*.json')):
    g=os.path.basename(f)[:3]
    d=json.load(open(f))
    for i,c in enumerate(d.get('concepts',[])):
        m=cmap(c['concept'])
        if m and m[1]=='g06': out['fam'][m[0]].append(('C',f'fam/{g}:C{i}',c))
    for i,c in enumerate(d.get('multi',[])):
        m=cmap(c['concept'])
        if m and m[1]=='g06': out['fam'][m[0]].append(('M',f'fam/{g}:M{i}',c))
    for i,c in enumerate(d.get('findings',[])):
        k=(c.get('code'),norm(c.get('at')))
        con=c.get('concept')
        m=cmap(con) if con else None
        cc=m[0] if m else byloc_find.get(k)
        if cc is None:
            if g=='g06': famfind_unplaced.append((i,c))
            continue
        if canon.get(cc,(cc,'?'))[1]=='g06' or cc in MINE:
            if cc in MINE: out['fam'][cc].append(('F',f'fam/{g}:F{i}',c))
for f in sorted(glob.glob('conv/fresh-r*.json')):
    d=json.load(open(f))
    for i,c in enumerate(d['fresh']):
        if c.get('verdict','confirmed')=='refuted': continue
        m=cmap(c['concept'])
        if m and m[1]=='g06': out['fresh'][m[0]].append((f"conv/{os.path.basename(f)[:-5]}:{i}",c))
for f in sorted(glob.glob('close/*.ver.json')):
    d=json.load(open(f))
    for i,c in enumerate(d.get('missed',[])):
        if isinstance(c,dict):
            m=cmap(c.get('concept'))
            if m and m[1]=='g06': out['missed'][m[0]].append((f"{f}:missed{i}",c))
            elif not m: unmapped['MISSED:'+str(c.get('concept'))]+=1
json.dump({k:dict(v) for k,v in out.items()},open('final/g06w/raw.json','w'),indent=1,default=str)
json.dump(famfind_unplaced,open('final/g06w/famfind_unplaced.json','w'),indent=1)
allc=set().union(*[set(v) for v in out.values()])
print('mine',len(MINE),'covered',len(allc),'missing',len(MINE-allc))
print('fam g06 findings unplaced',len(famfind_unplaced))
print([k for k in unmapped if str(k).startswith('MISSED')][:20])
print('unmapped total',len(unmapped))
for x in sorted(MINE-allc)[:40]: print(' NOSRC',x)
