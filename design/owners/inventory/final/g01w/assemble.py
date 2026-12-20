exec(open('final/g01w/build.py').read())
RIDX=json.load(open('final/g01w/rowidx.json'))
RANK={'owner':0,'copy':1,'local':2,'delegate':3,'glue':4,'dead':5,'test':6}
# refutations
REF_M_WHOLE={('g01',9),('g01',64)}
REF_D={('g01',0):[3],('g01',1):[0,1,2],('g01',18):[2],('g01',49):'all',('g01',55):[0],('g01',58):'all',('g10',9):'files_below panics'}
REF_IMPL={('g05',39):'crates/forge-ecosystems/src/sdk/lsp.rs:288'}
DROP_F={('g01',38),('g01',150),('g01',44)}
DRIFT_F={('g01',73),('g01',106),('g01',187),('g01',90)}
def crate_of(p):
    m=re.match(r'crates/([\w-]+)/',p or '')
    return m.group(1) if m else None
def module_of(p):
    c=crate_of(p)
    if not c: return None
    rest=re.sub(r'^crates/[\w-]+/','',p)
    rest=re.sub(r'^src/','',rest); rest=re.sub(r'\.rs$','',rest)
    parts=[x for x in rest.split('/') if x not in('mod','lib','main')]
    return c.replace('-','_')+('::'+'::'.join(parts) if parts else '')
data=G['data']
recs={}
dropped_src=set(); drift_src=set()
# map fam F ids refuted to their p1 sources
for c,v in data.items():
    for f in v['findings']:
        if f['_src'].startswith('fam/'):
            key=(f['_grp'],f['_idx'])
            if key in DROP_F: dropped_src.update(f.get('sources',[]))
            if key in DRIFT_F: drift_src.update(f.get('sources',[]))
def p1key(s):  # 'd28.findings.jsonl:33' -> 'p1/d28.findings:33'
    m=re.match(r'([\w.-]+?)\.jsonl:(\d+)',s)
    return 'p1/%s:%s'%(m.group(1),m.group(2)) if m else s
dropped_src={p1key(s) for s in dropped_src}; drift_src={p1key(s) for s in drift_src}
for c,v in sorted(data.items()):
    fam_family=collections.Counter()
    related=set(); unrowed=set()
    impl={}; src=[]; diffs=[]; owner_now=None; owner_should=None; enforce=None; notes=[]
    def add(p,l,k,s):
        if not p or not p.startswith('crates/') and not p.startswith('packs/') and not p.startswith('scripts/') and not p.startswith('python/') and not p.startswith('npm/') and not p.startswith('docs/') and not p.startswith('install'): return
        if k not in KINDS: k='local' if k in('other',None) else 'copy'
        if crate_of(p)=='forge-tests' and k in('owner',): pass
        a=at(p,l)
        if a in impl:
            if RANK[k]<RANK[impl[a]]: impl[a]=k
        else: impl[a]=k
    for m in v['fam']:
        key=(m['_grp'],m['_idx'])
        if key in REF_M_WHOLE: notes.append('refuted-merge %s'%m['_src'])
        src.append(m['_src'])
        if m.get('family'): fam_family[m['family']]+=3
        for s in m['implementations']:
            r=parse_impl(s) if isinstance(s,str) else None
            if not r: continue
            if key in REF_IMPL and REF_IMPL[key] in s: continue
            add(*r,m['_src'])
        rd=REF_D.get(key,[])
        for j,d in enumerate(m.get('differences') or []):
            if rd=='all' or (isinstance(rd,list) and j in rd) or (isinstance(rd,str) and rd in str(d)): continue
            diffs.append((m['_src'],d))
        if m.get('owner_now') and not owner_now: owner_now=m['owner_now']
        if m.get('owner_should') and not owner_should: owner_should=m['owner_should']
        if m.get('enforce') and not enforce: enforce=m['enforce']
    for m in v['fresh']:
        src.append(m['_src'])
        if m.get('family'): fam_family[m['family']]+=2
        for s in m.get('implementations',[]):
            r=parse_impl(s)
            if r: add(*r,m['_src'])
    for r in v['rows']+v.get('rows_c',[]):
        src.append(r['_src'])
        if r.get('family') and r.get('family')!='spec': fam_family[r['family']]+=1
        if r.get('topic'): fam_family[r['topic']]+=1
        if r.get('item') and r['item'] in SPECLINE: src.append(SPECLINE[r['item']]+' ('+r['item']+')')
        if r.get('file') and 'module map' not in (r.get('note') or ''):
            p=normpath(r['file']); l=r.get('line')
            k=r.get('kind')
            add(p,l,k if k in KINDS else ('local' if k in(None,'other') else k),r['_src'])
            for s in r.get('same_as') or []:
                mm=re.match(r'^(crates/[^:]+):(\d+)$',s)
                if mm:
                    p2=normpath(mm.group(1)); l2=int(mm.group(2))
                    owners=RIDX.get(at(p2,l2))
                    if owners is None:
                        l2=resolve(p2,l2); owners=RIDX.get(at(p2,l2))
                    if owners is not None and c not in owners:
                        related.add('%s (%s)'%(at(p2,l2),'; '.join(owners))); continue
                    if owners is None and at(p2,l2) not in impl:
                        unrowed.add(at(p2,l2))
                    if at(p2,l2) not in impl: add(p2,l2,'copy' if k!='test' else 'test',r['_src'])
    for it in v.get('items',[]):
        src.append(it['_src'])
    findings=[]
    for f in v['findings']+v.get('findings_c',[]):
        if f['_src'].startswith('fam/') and (f['_grp'],f['_idx']) in DROP_F: continue
        if f['_src'] in dropped_src: continue
        nf=norm_finding(f,c,None)
        if f['_src'].startswith('fam/') and (f['_grp'],f['_idx']) in DRIFT_F or f['_src'] in drift_src:
            nf['severity']='drift'; nf['input']=''
        nf['_src']=f['_src']
        findings.append(nf)
    recs[c]=dict(concept=c,definition=G['defs'][c],impl=impl,src=src,diffs=diffs,owner_now=owner_now,owner_should=owner_should,enforce=enforce,findings=findings,related=sorted(related),unrowed=sorted(unrowed),fam_family=fam_family,notes=notes,raw=G['raw'][c])
json.dump(recs,open('final/g01w/recs.json','w'),indent=0,default=list)
print(len(recs))
