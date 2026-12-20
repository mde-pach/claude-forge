import json,re,os,collections,glob,subprocess
INV='/private/tmp/claude-503/s/086674814698/scratchpad/inv'
REPO='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'
os.chdir(INV)
d=json.load(open('final/g04w/raw.json'))
cdef={}
for l in open('final/canon.tsv'):
    p=l.rstrip('\n').split('\t')
    if p[2]=='g04': cdef.setdefault(p[1],p[3])
codes_map=json.load(open('close/codes-map.json'))
VOC={'DUP','INV1','INV2','INV3','INV4','INV5','INV6','INV7','INV8','DEAD','SIZE','DOC','VIS','ERR','LIT','KNOB','COMPAT','NAME','PERF','RACE','GAP','DRIFT'}|{f'DR{i}' for i in range(1,17)}
KINDS={'owner','delegate','copy','local','glue','dead','test'}
LAYER={'forge-core':0,'forge-packs':1,'forge-model':2,'forge-guard':2,'forge-sdk':3,'forge-ecosystems':3,'forge-extensions':3,
 'forge-tools':4,'forge-services':4,'forge-check':4,'forge-capabilities':4,'forge-apply':4,'forge-app':5,'forge-launcher':5,'forge-cli':6,'forge-tests':9}
ov=json.load(open('final/g04w/overrides.json')) if os.path.exists('final/g04w/overrides.json') else {}
def norm(p):
    if not p or not isinstance(p,str): return p
    p=p.strip()
    m=re.match(r'^(.*?)(:\d+.*)?$',p)
    path,rest=m.group(1),m.group(2) or ''
    if '..' in path: path=os.path.normpath(path)
    path=re.sub(r'^\./','',path)
    rest=re.sub(r':None$','',rest)
    rest=re.sub(r'^(:\d+)[-,/].*$',r'\1',rest)
    return path+rest
def crate(p):
    m=re.match(r'crates/([^/]+)/',p or ''); return m.group(1) if m else None
def at_of_row(r):
    f=r.get('file'); l=r.get('line')
    if not f or f=='None': return None
    f=str(f)
    if re.search(r':\d+',f): return norm(f)
    return norm(f+(f':{l}' if l not in (None,'None') else ''))
def is_spec(r): return r.get('family')=='spec' or ('item' in r and 'file' not in r)
def is_module(r): return str(r.get('note','')).startswith('module,')
LOC=re.compile(r'((?:crates|packs|spec|scripts|docs|design|schemas|python|\.github)[^\s,;()`\']*?(?::\d+)?)(?=[\s,;()`\']|$)')
def parse_impl(s):
    s=s.strip()
    m=re.match(r'^(\S+)\s*(.*)$',s)
    loc=m.group(1); rest=m.group(2)
    loc=re.sub(r'(:\d+)/[\d/]+$',r'\1',loc)
    kind=None
    mk=re.match(r'^(test copy|owner of applying|owner of the switch|owner|delegate|copy|local|glue|dead|test)\b',rest)
    if mk:
        k=mk.group(1); kind='copy' if k=='test copy' else ('owner' if k.startswith('owner') else k)
    else:
        mk=re.search(r'\((owner|delegate|copy|local|glue|dead|test)\b[^)]*\)\s*$',rest)
        if mk: kind=mk.group(1)
        elif re.search(r'\bcopy\b',rest): kind='copy'
    if 'test copy' in rest[:12]: kind='copy'
    return norm(loc),kind,rest
def split_diff(x):
    x=x.strip(); tick=False; cut=None
    for i,ch in enumerate(x):
        if ch=='`': tick=not tick
        elif ch==':' and not tick and i+1<len(x) and x[i+1]==' ':
            cut=i; break
    if cut is not None and cut<160:
        inp=x[:cut].strip(); ans=x[cut+1:].strip()
    else:
        inp=x; ans=x
    return {'input':inp,'answers':[a.strip() for a in re.split(r';\s+',ans) if a.strip()]}
SM=json.load(open('final/g04w/specmap.json'))
ROWIDX=json.load(open('final/g04w/rowidx.json'))
ITEM=re.compile(r'^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+|const\s+|unsafe\s+)*(fn|struct|enum|const|static|type|trait|impl|mod)\b')
def resolve(t):
    p,_,ln=t.partition(':')
    try:
        L=open(os.path.join(REPO,p),errors='replace').read().split('\n'); i=int(ln)-1
    except Exception: return t
    if i<len(L) and ITEM.match(L[i]): return f"{p}:{i+1}"
    t2=L[i].strip() if i<len(L) else ''
    if t2.startswith('///') or t2.startswith('#[') or not t2:
        j=i
        while j<len(L) and (not L[j].strip() or L[j].strip().startswith('///') or L[j].strip().startswith('#[')): j+=1
        if j<len(L) and ITEM.match(L[j]): return f"{p}:{j+1}"
    j=i
    while j>=0:
        if ITEM.match(L[j]): return f"{p}:{j+1}"
        j-=1
    return t
def gapof(src):
    s=src
    m=re.match(r'close/c(\d+)',s)
    if m:
        n=int(m.group(1)); return {4:'G4',5:'G5',6:'G6',7:'G7',8:'G8',9:'G9',10:'G10',11:'G11',12:'G12',13:'G13',14:'G14',15:'G15'}.get(n,'G2')
    if s.startswith('conv/'): return 'G1'
    return 'G2'
SEV={'defect','drift','smell'}
out=[]; orphans=[]
allf=0
for c in sorted(k for k in d if not k.startswith('__')):
    v=d[c]; o=ov.get(c,{})
    impls=collections.OrderedDict(); sources=[]; famset=collections.Counter()
    def add(at,kind,why=None,force=False):
        if not at: return
        at=norm(at)
        if at in impls:
            if force or (impls[at] in (None,) and kind): impls[at]=kind
            return
        impls[at]=kind
    specitems=[]
    for r in v.get('rows',[]):
        sources.append(r['_src'])
        if is_spec(r):
            specitems.append(r.get('item'))
            if r.get('topic'): famset[r.get('topic')]+=0.5
            continue
        famset[r.get('family')]+=1
        if is_module(r): continue
        a=at_of_row(r)
        if not a or a.startswith('None'): continue
        k=r.get('kind') if r.get('kind') in KINDS else None
        add(a,k)
    for m in v.get('multi',[]):
        sources.append(m['_src'])
        for s in m['implementations']:
            loc,k,_=parse_impl(s)
            if loc.startswith('spec/'): continue
            add(loc,k,force=True)
    for f in v.get('fresh',[]):
        sources.append(f['_src'])
        for s in f.get('implementations',[]):
            loc,k,_=parse_impl(s)
            if loc.startswith('spec/'): continue
            add(loc,k)
    for it in v.get('items',[]): sources.append(it['_src'])
    # module rows as owner if nothing else
    if not impls:
        for r in v.get('rows',[]):
            if not is_spec(r) and is_module(r):
                add(at_of_row(r),'owner')
    # same_as of copy rows
    sameas={}
    xref=[]
    for r in v.get('rows',[]):
        if r.get('kind')=='copy':
            a=at_of_row(r); tl=[]
            for t in r.get('same_as') or []:
                if not (isinstance(t,str) and t.startswith('crates/')): continue
                t=norm(t)
                if t in impls: tl.append(t); continue
                hit=ROWIDX.get(t)
                if hit:
                    other=[h for h in hit if h[0]!=c]
                    if other and not [h for h in hit if h[0]==c]:
                        tl.append(t); xref.append(f"same_as {t} is a row of '{other[0][0]}' ({other[0][1]})"); continue
                    impls[t]=None; tl.append(t)
                else:
                    rt=resolve(t); impls.setdefault(rt,None); tl.append(rt)
            if a: sameas[a]=tl
    for a,k in o.get('impl_set',{}).items(): impls[norm(a)]=k
    if not impls or o.get('from_finding_impls'):
        fk=o.get('from_finding_impls')
        locs=[]
        for f in v.get('findings',[]):
            if f.get('verdict')=='refuted': continue
            for x in [f.get('at')]+list(f.get('others') or []):
                if isinstance(x,str) and x.startswith('crates/') and re.search(r':\d+',x):
                    r_=resolve(norm(x))
                    if r_ not in locs: locs.append(r_)
                if not fk: break
        for i,x in enumerate(locs):
            impls.setdefault(x, fk or ('owner' if i==0 else 'local'))
    if c in SM:
        for t in SM[c]['tests']: impls.setdefault(norm(t),'test')
    for a,t in o.get('same_as',{}).items(): sameas[norm(a)]=t
    for a in o.get('impl_drop',[]): impls.pop(norm(a),None)
    hasowner=any(k=='owner' for k in impls.values())
    for a in list(impls):
        if impls[a] is None: impls[a]=o.get('default_kind','copy' if hasowner else 'owner')
    # findings
    fl=collections.OrderedDict()
    for f in v.get('findings',[]):
        sources.append(f['_src'])
        if f.get('verdict')=='refuted': continue
        if f['_src'] in o.get('drop_findings',[]): continue
        code=codes_map.get(f.get('code'),f.get('code'))
        if code not in VOC: 
            orphans.append(f); continue
        at=norm(f.get('at')) if f.get('at') else None
        if not at or at=='None':
            continue  # empty d28 ARCHGAP twins: covered by fam twin
        key=(code,at)
        if key in fl:
            fl[key]['_srcs'].append(f['_src'])
            for x in f.get('others') or []:
                x=norm(x)
                if x not in fl[key]['others']: fl[key]['others'].append(x)
            if not fl[key].get('input') and f.get('input'): fl[key]['input']=f['input']
            continue
        fam=f.get('family') or o.get('family') or (famset.most_common(1)[0][0] if famset else 'tool-run')
        sev=f.get('severity') if f.get('severity') in SEV else 'smell'
        rec={'code':code,'family':fam,'concept':c,'at':at,'others':[norm(x) for x in (f.get('others') or []) if x],
             'what':f.get('what',''),'evidence':f.get('evidence',''),'severity':sev,'input':f.get('input') or '',
             'verdict':'confirmed','gap':gapof(f['_src']),'_srcs':[f['_src']]}
        fl[key]=rec
    for f in v.get('fresh',[]):
        w=f.get('what','')
        mc=re.match(r'^(DUP|DIFFERENCE|DRIFT|ERR|DEAD|GAP|RACE|PERF|DOC|NAME|VIS|LIT)\b',w)
        code={'DIFFERENCE':'DUP'}.get(mc.group(1),mc.group(1)) if mc else 'DUP'
        locs=[parse_impl(s)[0] for s in f.get('implementations',[])]
        at=locs[0] if locs else None
        key=(code,at)
        if key in fl: fl[key]['_srcs'].append(f['_src']); continue
        fl[key]={'code':code,'family':o.get('family') or (famset.most_common(1)[0][0] if famset else 'tool-run'),'concept':c,'at':at,'others':locs[1:],
          'what':w,'evidence':f.get('evidence',''),'severity':f.get('severity') if f.get('severity') in SEV else 'smell','input':f.get('input',''),'verdict':'confirmed','gap':'G1','_srcs':[f['_src']]}
    for x in o.get('add_findings',[]):
        x=dict(x); x.setdefault('concept',c); x.setdefault('verdict','confirmed'); x.setdefault('others',[]); x.setdefault('input','')
        x.setdefault('family',o.get('family') or (famset.most_common(1)[0][0] if famset else 'tool-run'))
        x['at']=norm(x['at']); x['others']=[norm(y) for y in x['others']]
        x['_srcs']=[x.pop('src','g04-final')]
        fl[(x['code'],x['at'])]=x
    for key,patch in o.get('patch_findings',{}).items():
        code,at=key.split('@',1)
        if (code,at) in fl: fl[(code,at)].update(patch)
    for key in o.get('drop_findings_at',[]):
        code,at=key.split('@',1)
        if (code,at) in fl: sources.extend(fl[(code,at)]['_srcs']); fl.pop((code,at))
    findings=[]
    for k,f in fl.items():
        if f['at']=='DROP': continue
        sources.extend(s for s in f['_srcs'] if s not in sources)
        f2={kk:vv for kk,vv in f.items() if kk!='_srcs'}
        if f2['severity']!='defect' and 'input' in f2 and not f2['input']: f2.pop('input')
        findings.append(f2)
    allf+=len(findings)
    # owner_now
    impls={a:k for a,k in impls.items() if a and re.match(r'^(crates|packs|spec|scripts|docs|design|schemas|python|install\.sh|\.github|clippy|ARCHITECTURE|Cargo)',a)}
    if not any(k=='owner' for k in impls.values()) and not o.get('keep_no_owner'):
        cand=[a for a,k in impls.items() if k in ('local','glue','test')]
        if cand and not any(k=='copy' for k in impls.values()):
            best=sorted(cand,key=lambda a:(LAYER.get(crate(a),8),a))[0]; impls[best]='owner'
    owners=[a for a,k in impls.items() if k=='owner']
    def lay(a): return LAYER.get(crate(a),8)
    mo=None
    for m in v.get('multi',[]):
        t=m['owner_now'].strip()
        if t.lower().startswith('none'): mo='none'; break
        mm=re.search(r'(crates/[^\s,;()]+?:\d+)',t)
        if mm: mo=norm(mm.group(1)); break
    owner_now=o.get('owner_now') or (mo if mo and (mo=='none' or mo in impls) else None) or (sorted(owners,key=lambda a:(lay(a)))[0] if owners else 'none')
    if owner_now!='none' and owner_now in impls and impls[owner_now]!='owner' and not o.get('owner_now'): impls[owner_now]='owner'
    copies=[a for a,k in impls.items() if k=='copy']
    diffs=[]
    for m in v.get('multi',[]):
        for x in m['differences']:
            if re.match(r'^(same|none found|identical|agree|none$)',x.strip(),re.I): continue
            diffs.append(split_diff(x))
    if 'differences' in o: diffs=o['differences']
    diffs=[x for x in diffs if not any(x['input'].startswith(p) for p in o.get('drop_diffs',[]))]+o.get('add_diffs',[])
    status=o.get('status')
    if not status:
        if copies: status='multi-differ' if diffs else 'multi-same'
        elif owner_now=='none' and len(owners)>=2: status='multi-differ' if diffs else 'multi-same'
        elif not owners: status='no-owner'
        else: status='single'
    should=o.get('owner_should')
    if not should:
        ms=[m['owner_should'] for m in v.get('multi',[])]
        if ms: should=ms[0]
        elif owner_now!='none':
            p=owner_now.split(':')[0]; cr=crate(p)
            mod=re.sub(r'^crates/[^/]+/src/','',p); mod=re.sub(r'(/mod)?\.rs$','',mod).replace('/','::')
            should=f"{(cr or '').replace('-','_')}::{mod}" if cr else p
        else: should=''
    enforce=o.get('enforce')
    if not enforce and status in ('multi-same','multi-differ'):
        cp=[a for a,k in impls.items() if k=='copy']
        own=owner_now if owner_now!='none' else should
        enforce=f"delete the copies ({', '.join(cp[:6])}{', ...' if len(cp)>6 else ''}) and call {own}; keep that owner's helpers pub(crate) or private so a copy cannot be rebuilt from them; a CI pattern check (scripts/ci/architecture.py) for the copied text outside the owner's module"
    if not enforce:
        es=[m['enforce'] for m in v.get('multi',[])]
        if es: enforce=es[0]
        elif status=='single': enforce='single owner today: keep its helpers private (pub(crate) or private), callers go through the owner'
        else: enforce=''
    fam=o.get('family') or (famset.most_common(1)[0][0] if famset else 'tool-run')
    if fam=='spec' and famset: fam=[x for x,_ in famset.most_common() if x!='spec'][0] if len(famset)>1 else fam
    rec={'concept':c,'definition':o.get('definition') or cdef.get(c,''),'family':fam,
         'implementations':[dict({'at':a,'kind':k},**({'same_as':sameas.get(a) or ([owner_now] if owner_now!='none' and owner_now!=a else [x for x in impls if impls[x]=='copy' and x!=a][:3])} if k=='copy' else {})) for a,k in impls.items()],
         'owner_now':owner_now,'owner_should':should,'status':status,'differences':diffs,'findings':findings,
         'enforce':enforce,'sources':list(dict.fromkeys(sources+[f"spec:{i}" for i in specitems]+o.get('sources',[]))),}
    if xref: rec['cross_refs']=xref
    if specitems: rec['spec_items']=specitems
    out.append(rec)
with open('final/ledger-g04-tools.jsonl','w') as fh:
    for r in out: fh.write(json.dumps(r,ensure_ascii=False)+'\n')
with open('final/ledger-g04-tools.findings-orphans.jsonl','w') as fh:
    for r in orphans: fh.write(json.dumps(r,ensure_ascii=False)+'\n')
st=collections.Counter(r['status'] for r in out)
print(len(out),st,'findings',allf,'orphans',len(orphans))
