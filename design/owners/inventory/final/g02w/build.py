import json,re,os,collections,glob
W='/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/g02w'
os.chdir(W)
J={}
for f in sorted(glob.glob('j/j*.py')): exec(open(f).read())
raw=json.load(open('raw.json')); defs=json.load(open('defs.json'))
codes=json.load(open('../../close/codes-map.json'))
VOC=set(['DUP','DEAD','SIZE','DOC','VIS','ERR','LIT','KNOB','COMPAT','NAME','PERF','RACE','GAP','DRIFT']+['INV%d'%i for i in range(1,9)]+['DR%d'%i for i in range(1,17)])
REFUTED_SRC={'close/c07-err-3-f11','fam/g02:F37','fam/g02:F93','fam/g04:F149','p1/p16-f85'}
INPUT_FIX={ # (concept, code, path:line) -> new input
 ('logical records of a Dockerfile','DUP','crates/forge-extensions/src/docker/nonroot.rs:108'):'a Dockerfile line `RUN a \\\\<form feed>`: nonroot continues the record (`\\\\\\s*$`), the engine\'s data `\\\\[ \\t]*$` does not (CRLF does not differ: str::lines strips the \\r in both)',
 ('whether a value reads as on','DUP','crates/forge-check/src/exec/keys/doc.rs:38'):'pyproject `xfail_strict = " yes"` (TOML string with a space): truthy on, key_true off; `xfail_strict = 1`: truthy off, key_true on',
 ('include paths a config names','DUP','crates/forge-tools/src/config/dialect.rs:711'):'ESLint config line `import other from "./.forge/tools/eslint.config.mjs.orig";`: imports() true (substring), remove_include drops that unrelated line',
 ('text of a JSON value','DUP','crates/forge-core/src/keypath.rs:11'):'a JSON tool report field 1.0: keypath::text "1", read/json text "1.0"; a null value: keypath "", keys.rs as_text "null", read/json and pattern None',
}
def npath(a):
    a=(a or '').strip()
    m=re.match(r'^([^\s:()]+)(?::(\d+))?',a)
    if not m: return None
    p=m.group(1)
    if '/' in p: p=os.path.normpath(p)
    elif not re.match(r'^\d\d\.\d+',p): return None
    else: p='spec:'+p
    return p+(':'+m.group(2) if m.group(2) else '')
def kind_of_text(s,default):
    s=s.lower()
    for k in ('owner','delegate','copy','local','glue','dead','test'):
        if re.search(r'\b%s\b'%k,s): return k
    return default
KMAP={'owner':'owner','delegate':'delegate','copy':'copy','local':'local','glue':'glue','dead':'dead','test':'test'}
def rowkind(k): return KMAP.get(k,'local')
def fam_of(v):
    c=collections.Counter(r.get('family') for r in v['rows'] if r.get('family'))
    return c.most_common(1)[0][0] if c else 'documents-config'
ledger=[]; orphans=[]; dropped=0; stats=collections.Counter()
allfind=0
for c,v in raw.items():
    j=J.get(c)
    assert j, c
    fam=fam_of(v)
    impl=collections.OrderedDict(); srcs=[]
    multi=j['status'] in ('multi-same','multi-differ','no-owner')
    for r in v['rows']:
        at=None
        if r.get('file'):
            f=r['file']; at=npath(f if (':' in f or not r.get('line')) else '%s:%s'%(f,r['line']))
            if at is None and r['file']: at=os.path.normpath(r['file'])
        elif r.get('id'): at=npath(r['id'].split(' ')[0])
        elif r.get('item'): at=npath(str(r['item']))
        srcs.append(r['_src'])
        if not at: continue
        k='test' if r.get('kind')=='test' else rowkind(r.get('kind'))
        if at.startswith('spec:'): k='local'
        impl.setdefault(at,k)
    for x in v['fam']:
        srcs.append(x['_src'])
        if x['_kind'] in ('multi','concepts'):
            for s in x.get('implementations') or []:
                at=npath(s)
                if at and at not in impl: impl[at]=kind_of_text(s[len(s.split(' ')[0]):],'copy' if multi else 'local')
        for y in x.get('_ver',[]): srcs.append(y['_src'])
    for x in v['fresh']+v['missed']+v['ver']: srcs.append(x['_src'])
    for at,k in j.get('extra',[]):
        at=npath(at) or at; impl[at]=k
    for at,k in j.get('kinds',{}).items():
        at=npath(at) or at
        impl[at]=k
    now=j['now']
    if now!='none':
        nat=npath(now)
        if nat not in impl: impl[nat]='owner'
        else: impl[nat]='owner' if impl[nat] in ('local','copy','delegate') and j['status']=='single' else impl[nat]
        if impl[nat]!='owner': impl[nat]='owner'
    for a in list(impl):
        if impl[a]=='owner' and npath(now)!=a: impl[a]='local'
    # findings
    F=collections.OrderedDict()
    def addfind(x,src,kindsrc):
        global dropped
        if src in REFUTED_SRC: dropped+=1; return
        code=x.get('code') or ('DUP' if kindsrc=='fresh' else None)
        code=codes.get(code,code)
        if code not in VOC: code={'COPY':'DUP','DEFECT':'DUP','DIFFERENCE':'DUP'}.get(code,code)
        at=x.get('at') or ('%s:%s'%(x['file'],x['line']) if x.get('file') else None)
        if (not at or at.startswith('None')) and (x.get('others') or x.get('implementations')):
            o=(x.get('others') or x.get('implementations'))
            at=o[0]
        nat=npath(at) or (at or '')
        others=x.get('others') or x.get('same_as') or []
        if isinstance(others,str): others=[others]
        if kindsrc=='fresh' and x.get('implementations'): others=x['implementations']
        others=[npath(o) or o for o in others]
        others=[o for o in others if o and o!=nat]
        what=x.get('what') or x.get('summary') or ''
        if kindsrc=='fresh' and ':' in what[:6]: what=what.split(':',1)[1].strip()
        sev=x.get('severity') or ('drift' if code=='DUP' else 'smell')
        key=(code,nat)
        e=F.get(key)
        if not e:
            e=F[key]=dict(code=code,family=fam,concept=c,at=nat,others=[],what=what,evidence=str(x.get('evidence') or ''),severity=sev,input=str(x.get('input') or ''),verdict='confirmed',gap='G2',sources=[])
        for o in others:
            if o not in e['others']: e['others'].append(o)
        if len(what)>len(e['what']): e['what']=what
        if not e['evidence'] and x.get('evidence'): e['evidence']=str(x['evidence'])
        if not e['input'] and x.get('input'): e['input']=str(x['input'])
        rank={'defect':2,'drift':1,'smell':0}
        if rank.get(sev,0)>rank.get(e['severity'],0): e['severity']=sev
        e['sources'].append(src)
    for x in v['fam']:
        if x['_kind']=='findings': addfind(x,x['_src'],'fam')
    for x in v['findings']: addfind(x,x['_src'],'p')
    for x in v['fresh']: addfind(x,x['_src'],'fresh')
    for x in v['missed']: addfind(x,x['_src'],'missed')
    for f in j.get('newf',[]):
        f=dict(f); s=f.pop('src','final/g02:read'); addfind(f,s,'new')
    fl=[]
    for (code,nat),e in F.items():
        k=(c,code,nat)
        if k in INPUT_FIX: e['input']=INPUT_FIX[k]
        if code=='DUP' and not e['others']:
            e['others']=[a for a,kk in impl.items() if a!=nat and kk in ('owner','copy')][:8]
        if e['severity']=='defect' and not e['input']:
            e['severity']='drift'; e['what']+=' (no observable input established; downgraded to drift)'
        if e['severity']!='defect': e.pop('input') if not e['input'] else None
        e['sources']=sorted(set(e['sources']))
        fl.append(e)
    allfind+=len(fl)
    implist=[{'at':a,'kind':k} for a,k in impl.items()]
    diffs=[{'input':i,'answers':a} for i,a in j.get('diffs',[])]
    st=j['status']
    ncopy=sum(1 for i in implist if i['kind']=='copy')
    if st=='single' and ncopy: stats['single_with_copy']+=1; print('WARN single with copy',c,[i for i in implist if i['kind']=='copy'])
    if st=='multi-differ' and not diffs: print('WARN differ no diffs',c)
    stats[st]+=1
    ledger.append(dict(concept=c,definition=defs.get(c,''),family=fam,implementations=implist,owner_now=now,owner_should=j['should'],status=st,differences=diffs,findings=fl,enforce=j['enforce'],sources=sorted(set(srcs))))
with open('../ledger-g02-documents.jsonl','w') as f:
    for l in ledger: f.write(json.dumps(l,ensure_ascii=False)+'\n')
away=json.load(open('away.json'))
fam02=json.load(open('../../fam/g02-documents.json'))
with open('../ledger-g02-documents.findings-orphans.jsonl','w') as f:
    for src,loc,at,code,what,vs in away:
        if 'refuted' in vs: dropped+=1; continue
        x=fam02['findings'][int(src.split(':F')[1])]
        f.write(json.dumps(dict(code=codes.get(x['code'],x['code']),at=npath(x.get('at')) or x.get('at'),others=[npath(o) or o for o in x.get('others',[])],what=x.get('what'),evidence=x.get('evidence'),severity=x.get('severity'),input=x.get('input',''),verdict='confirmed' if 'confirmed' in vs else 'unverified',source=src,handoff_concept=loc[0] if loc else None,handoff_group=loc[1] if loc else None),ensure_ascii=False)+'\n')
print(stats, 'findings',allfind,'dropped',dropped,'concepts',len(ledger))
