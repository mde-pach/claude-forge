import sys; sys.path.insert(0,'.')
from refs import *
recs,orph=load_ledger()
def norm_at(a):
    a=str(a or '').strip()
    m=re.match(r'^(.*?):(\d+)',a)
    p,l=(m.group(1),m.group(2)) if m else (a,'')
    p=os.path.normpath(p) if p else p
    return p,l
def toks(s): return set(re.findall(r'[a-z0-9_]{3,}',str(s).lower()))
pool=[]  # (recidx or None, finding)
for i,r in enumerate(recs):
    for x in r['findings']: pool.append((i,x))
for fn,x in orph: pool.append((('orph',fn),x))
idx_codeat=collections.defaultdict(list); idx_at=collections.defaultdict(list); idx_file=collections.defaultdict(list); idx_what={}
for j,(i,x) in enumerate(pool):
    p,l=norm_at(x.get('at')); idx_codeat[(x.get('code'),p,l)].append(j); idx_at[(p,l)].append(j); idx_file[p].append(j)
    idx_what.setdefault(re.sub(r'\W+',' ',str(x.get('what',''))).strip().lower()[:200],j)
    for o in x.get('others',[]) or []:
        po,lo=norm_at(o); idx_file[po].append(j)
ref=collections.defaultdict(list)
def resolve(p, at=None):
    if p[0]=='id': return [p[1]] if p[1] in SRC else []
    if p[0]=='line':
        _,tag,n,sty=p
        offs=[0,1] if sty in ('.f','famsrc') else [1,0]
        cands=[('%s#%d'%(tag,n-o)) for o in offs]
        cands=[c for c in cands if c in SRC]
        if at is not None:
            for c in cands:
                if fpath(SRC[c]['obj'].get('at'))==fpath(at): return [c]
        return cands[:1]
    return []
def refs_of(x):
    out=[]
    for k in ('src','source','sources'):
        v=x.get(k)
        if v is None: continue
        for s in (v if isinstance(v,list) else [v]):
            for p in parse(s): out+=resolve(p,x.get('at'))
    return out
for j,(i,x) in enumerate(pool):
    for k in refs_of(x): ref[k].append(j)
for r in recs:
    for s in r.get('sources',[]):
        for p in parse(s):
            for k in resolve(p): ref[k].append(('recsrc',r['concept']))
# transitive fam -> p1
changed=True
while changed:
    changed=False
    for k,o in SRC.items():
        if o['kind']=='fam' and k in ref:
            for s in o['obj'].get('sources',[]):
                for p in parse(s):
                    for kk in resolve(p,o['obj'].get('at')):
                        if kk not in ref: ref[kk].append(('via',k)); changed=True
# refuted
refuted={}
for f in sorted(glob.glob(B+'ver/g*.json')):
    g=os.path.basename(f).split('-')[0]
    for i,v in enumerate(json.load(open(f))['verdicts']):
        if v['verdict']!='refuted': continue
        m=re.match(r'^F(\d+)\b',v['claim'])
        if m: refuted['fam/%s:F%s'%(g,m.group(1))]='ver/%s:%d %s'%(g,i,v['claim'][:80])
for k,o in SRC.items():
    if isinstance(o['obj'],dict) and o['obj'].get('verdict')=='refuted': refuted[k]='own verdict refuted'
def content(o):
    if not isinstance(o,dict):
        s=o; p=None
        m=re.search(r'(crates/[\w/.-]+\.rs|packs/[\w/.-]+|[\w/.-]+\.(?:md|yaml|py|toml|rs))[:-](\d+)',s)
        if not m: return None
        p,l=os.path.normpath(m.group(1)),m.group(2)
        what=s; code=None
    else:
        p,l=norm_at(o.get('at')); what=o.get('what') or o.get('summary') or ''; code=o.get('code')
        if not p and o.get('implementations'):
            m=re.match(r'^(\S+?):(\d+)',str(o['implementations'][0])); 
            if m: p,l=os.path.normpath(m.group(1)),m.group(2)
        if o.get('file') and not p: p,l=o['file'],str(o.get('line',''))
    if (code,p,l) in idx_codeat: return ('codeat',idx_codeat[(code,p,l)][0])
    w=re.sub(r'\W+',' ',str(what)).strip().lower()[:200]
    if w in idx_what: return ('what',idx_what[w])
    T=toks(what)
    best=(0,None)
    for j in set(idx_at.get((p,l),[]))|set(idx_file.get(p,[])):
        T2=toks(pool[j][1].get('what',''))|toks(pool[j][1].get('evidence',''))
        if not T or not T2: continue
        s=len(T&T2)/len(T)
        if (p,l) in [norm_at(pool[j][1].get('at'))]: s+=0.15
        if s>best[0]: best=(s,j)
    if best[0]>=0.55: return ('sim%.2f'%best[0],best[1])
    return None
status={}
for k,o in SRC.items():
    if k in ref: status[k]=('ref',ref[k][0]); continue
    c=content(o['obj'])
    if c: status[k]=('content',c); continue
    if k in refuted: status[k]=('refuted',refuted[k]); continue
    status[k]=('none',None)
# improved refutation detection
def mark_ref(k,why):
    if k in SRC and k not in refuted: refuted[k]=why
for f in sorted(glob.glob(B+'ver/g*.json')):
    g=os.path.basename(f).split('-')[0]
    for i,v in enumerate(json.load(open(f))['verdicts']):
        if v['verdict']!='refuted': continue
        cl=v['claim']
        for n in re.findall(r'(?:^|[\s/(])F(\d+)\b',cl[:40])+re.findall(r'^finding\s*[#\[]\s*(\d+)',cl):
            mark_ref('fam/%s:F%s'%(g,n),'ver/%s:%d refuted: %s'%(g,i,cl[:100]))
for f in sorted(glob.glob(B+'close/*.ver.json')):
    tag='close/'+os.path.basename(f)[:-len('.ver.json')]
    for i,v in enumerate(json.load(open(f))['verdicts']):
        if v['verdict']!='refuted': continue
        cl=v['claim']
        m=re.match(r'^\s*(?:\[|finding\s*\[?|F)(\d+)\]?',cl)
        ats=set(re.findall(r'([\w./-]+\.(?:rs|md|yaml|py|toml|ts|mdx|json)):(\d+)',cl))
        for k,o in SRC.items():
            if not k.startswith(tag+'#'): continue
            p,l=norm_at(o['obj'].get('at'))
            hit=any(p.endswith(a) and l==b for a,b in ats)
            if m and k==tag+'#'+m.group(1) and (hit or not ats): hit=True
            if hit: mark_ref(k,'%s.ver:%d refuted: %s'%(tag,i,cl[:100]))
for k,o in SRC.items():
    if status[k][0]=='none' and k in refuted: status[k]=('refuted',refuted[k])
