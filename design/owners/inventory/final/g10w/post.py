import json,re,os,collections
os.chdir(os.path.dirname(os.path.abspath(__file__)))
b=json.load(open('bundles.json'))
L=[json.loads(l) for l in open('../ledger-g10-tests.jsonl')]
OV={}
if os.path.exists('ov.py'): exec(open('ov.py').read())
SPEC="one test per spec item: the test named after the item (sNN_MMM[_x]) in the behaviour suite is the only pin; library-crate test targets are deleted (INV8) and a CI check over `cargo nextest list --message-format json` fails when one item id has tests in two binaries"
SPECENF="one test per spec item: the test named after the item (sNN_MMM[_x]) is the only pin; a CI check (scripts/ci) over `cargo nextest list --message-format json` maps each spec item id to one test-name prefix and fails when a second test asserts the same behaviour"
def modpath(at):
    f=at.split(':')[0]
    m=re.match(r'crates/([^/]+)/src/(.*)\.rs$',f)
    if m:
        cr=m.group(1).replace('-','_'); mod=re.sub(r'(^|/)(mod|lib|main)$','',m.group(2))
        mod=re.sub(r'^bin/','bin::',mod)
        return cr+('::'+mod.replace('/','::') if mod else '')
    m=re.match(r'crates/([^/]+)/tests/(.*)\.rs$',f)
    if m:
        cr=m.group(1).replace('-','_'); mod=re.sub(r'/(mod|main)$','',m.group(2))
        return cr+'::tests::'+mod.replace('/','::')
    return f
def harness_mod(t):
    t=t or ''
    for pat,mod in [(r'Selector::|selector',"selector"),(r'Session::|Cycle::|HookResponse::|session',"session"),(r'Run::|Forge::|run::',"run"),
                    (r'Project::',"project"),(r'release::',"release"),(r'report::',"report"),(r'pack_test',"pack_test"),(r'http::',"http"),
                    (r'\bgg\b|gg::|gg\.rs',"gg"),(r'paths::|paths\.rs',"paths"),(r'process::',"process"),(r'terminal',"terminal"),(r'state\.rs|state::',"state"),
                    (r'Pack::',"pack"),(r'\buv\b',"uv"),(r'fixtures',"fixtures")]:
        if re.search(pat,t): return 'forge_tests::'+mod
    return 'forge_tests::fixtures'
out=[]
for r in L:
    k=r['concept']; v=b[k]; M=[m for m,_ in v['multi']]
    if r['family']=='test': r['family']='tests'
    specdup=[m for m in M if 'one test per spec item' in m.get('owner_should','')]
    harn=[m for m in M if m.get('owner_should','').startswith('forge-tests harness')]
    impls=r['implementations']
    if r['owner_should'] and re.match(r'^crates/',r['owner_should']):
        r['owner_should']=modpath(r['owner_should']+'.rs' if not r['owner_should'].endswith('.rs') else r['owner_should'])
    if specdup and not harn:
        r['status']='multi-same'; r['owner_now']='none'
        tests=[i['at'] for i in impls if i['kind']=='test'] or [i['at'] for i in impls]
        m=re.search(r'at ft/(tests/\S+?):(\d+) test',r['definition'])
        first='crates/forge-tests/'+m.group(1) if m else (tests[0] if tests else '')
        r['owner_should']=modpath(first)+' (the test named after the item)'
        r['differences']=[]; r['enforce']=SPECENF
    elif harn and r['status'] in ('no-owner','?'):
        r['owner_should']=harness_mod(harn[0]['owner_should'])
        if r['enforce'] in ('?',''): r['enforce']=harn[0].get('enforce','?')
    if r['owner_should'] in ('?','') and impls and all(i['kind']=='test' for i in impls):
        r['owner_should']=modpath(impls[0]['at'])+' (the test named after the item)'
    for i in impls:
        if i['kind']=='test' and re.match(r'crates/[^/]+/src/',i['at']): i['kind']='owner' if len(impls)==1 else 'local'
    if r['enforce'].startswith('single owner: keep its helpers private') and impls and all(i['kind']=='test' for i in impls):
        r['enforce']=SPECENF
    elif r['enforce'].startswith('one test per spec item') and not all('/tests/' in i['at'] for i in impls):
        r['enforce']='single owner: keep its helpers private (pub(crate) at most) so callers go through %s; a CI DUP pattern on its literals'%r['owner_now']
    out.append(r)
# spec-item test concepts
for r in out:
    if not r['concept'].startswith('test of spec'): continue
    bad=r['status'] in ('no-owner','?') or r['owner_should'] in ('?','') or r['enforce'] in ('?','')
    if not bad: continue
    impls=r['implementations']
    for i in impls:
        if '/tests/' in i['at'] and i['kind'] in ('local','copy','test'): i['kind']='test'
    bins=set()
    for i in impls:
        m=re.match(r'crates/([^/]+)/tests/([^/.]+)',i['at'])
        bins.add((m.group(1),m.group(2)) if m else i['at'])
    suite=[i for i in impls if i['at'].startswith('crates/forge-tests/tests/forge/')]
    if len(bins)>1:
        r['status']='multi-same'
        for i in impls:
            if not i['at'].startswith('crates/forge-tests/tests/forge/'): i['kind']='copy'
    else:
        r['status']='single'
    base=suite or impls
    r['owner_now']=base[0]['at']
    mods=sorted(set(modpath(i['at']) for i in base))
    if len(mods)==1: r['owner_should']=mods[0]
    else:
        pre=mods[0]
        for m in mods[1:]:
            while not m.startswith(pre): pre=pre.rsplit('::',1)[0]
        r['owner_should']=pre
    r['enforce']=SPEC
    r['differences']=[]
# overrides
for r in out:
    o=OV.get(r['concept'])
    if not o: continue
    for kk,vv in o.items():
        if kk=='drop_f':
            r['findings']=[f for f in r['findings'] if (f['code'],f['at']) not in [tuple(x) for x in vv]]
        elif kk=='patch_f':
            for (c,a),p in vv.items():
                hit=[f for f in r['findings'] if f['code']==c and f['at']==a]
                assert hit,(r['concept'],c,a)
                for f in hit: f.update(p)
        elif kk=='add_f':
            for f in vv:
                f=dict(f); f.setdefault('concept',r['concept']); f.setdefault('verdict','confirmed'); f.setdefault('family',r['family']); f.setdefault('others',[]); f.setdefault('input',''); f.setdefault('evidence','')
                r['findings'].append(f)
        elif kk=='add_impl':
            for at,kd in vv.items():
                r['implementations']=[i for i in r['implementations'] if i['at']!=at]+[{'at':at,'kind':kd}]
            r['implementations'].sort(key=lambda i:i['at'])
        elif kk=='drop_diff_bad':
            r['differences']=[d for d in r['differences'] if len(d.get('answers',[]))>=2]
        elif kk=='kinds':
            for i in r['implementations']:
                if i['at'] in vv: i['kind']=vv[i['at']]
        else: r[kk]=vv
# global finding dedupe by (code, at)
best={}
def score(r,f):
    ats=[i['at'] for i in r['implementations']]
    if f['at'] in ats: return 3
    if f['at'].split(':')[0] in [a.split(':')[0] for a in ats]: return 2 if len(ats)>1 else 1
    return 0
for r in out:
    for f in r['findings']:
        key=(f['code'],f['at']); sc=score(r,f)
        if key not in best or sc>best[key][0]: best[key]=(sc,r['concept'])
order=sorted(range(len(out)),key=lambda i:0)
seen={}
for r in out:
    r['findings'].sort(key=lambda f: 0 if best[(f['code'],f['at'])][1]==r['concept'] else 1)
for r in sorted(out,key=lambda r:0):
    pass
for r in out:
    for f in list(r['findings']):
        key=(f['code'],f['at'])
        if best[key][1]==r['concept'] and key not in seen: seen[key]=f
for r in out:
    keep=[]
    for f in r['findings']:
        key=(f['code'],f['at'])
        if seen.get(key) is not f:
            o=seen[key]
            o.setdefault('src',[]); o['src']+= [s for s in f.get('src',[]) if s not in o['src']]
            for x in f.get('others',[]):
                if x not in o['others'] and x!=o['at']: o['others'].append(x)
            if not o.get('input') and f.get('input'): o['input']=f['input']
            continue
        seen[key]=f; keep.append(f)
    r['findings']=keep
# spec tests: kind test; DUP in a single concept -> multi-same
for r in out:
    if r['concept'].startswith('test of spec'):
        for i in r['implementations']:
            if ('/tests/' in i['at']) and i['kind'] in ('local','copy') and not i['at'].startswith('crates/forge-cli/tests/refusals.rs') or (i['kind']=='local' and '/tests/' in i['at']): i['kind']='test' if i['kind']=='local' else i['kind']
        if r['status']=='single' and not any(i['at'].startswith('crates/forge-tests/tests/forge/') for i in r['implementations']):
            m=re.match(r'test of spec (\d\d)\.',r['concept'])
            chap={'01':'s01','02':'s02_packs','03':'s03_conditions','04':'s04_rules','05':'s05_norms_capabilities_setups','06':'s06_tools','07':'s07_decisions','08':'s08_runs','09':'s09_session','10':'s10_apply','11':'s11_outputs_cli','12':'s12_distribution'}.get(m.group(1)) if m else None
            if chap and any(re.match(r'crates/forge-(core|guard|model|packs|cli)/tests/',i['at']) for i in r['implementations']):
                r['owner_should']='forge_tests::tests::forge::'+chap+' (moved from the library test target)'
                r['enforce']=SPEC
    if r['status']=='single':
        dups=[f for f in r['findings'] if f['code']=='DUP']
        if dups:
            r['status']='multi-same'
            oth=set(x for f in dups for x in f['others'])|set(f['at'] for f in dups)
            for i in r['implementations']:
                if i['at']!=r['owner_now'] and i['at'] in oth and i['kind'] in ('local','test'): i['kind']='copy' if i['kind']=='local' else 'test'
# line 0 -> 1
def z(a): return re.sub(r':0$',':1',a) if isinstance(a,str) else a
for r in out:
    for i in r['implementations']: i['at']=z(i['at'])
    r['owner_now']=z(r['owner_now'])
    for f in r['findings']:
        f['at']=z(f['at']); f['others']=[z(x) if re.search(r':\d+$',x) else x+':1' for x in f['others']]
    if r['implementations'] and all('/tests/' in i['at'] or i['at'].startswith('tests/') for i in r['implementations']) and not any(i['kind']=='test' for i in r['implementations']) and r['enforce'].startswith('single owner: keep its helpers private'):
        r['enforce']="test-local helper: private (not pub(crate)) in its test module; a second user moves it into the forge_tests harness, and the CI copy pattern over crates/forge-tests/tests rejects re-typed copies"
# hygiene
probs=[]
for r in out:
    for f in r['findings']:
        if f['code']=='DUP' and not f['others']: probs.append(('DUP-noothers',r['concept'],f['at']))
        if f['severity']=='defect' and not f.get('input'): probs.append(('defect-noinput',r['concept'],f['at']))
        if f['code'] not in 'DUP INV1 INV2 INV3 INV4 INV5 INV6 INV7 INV8 DR1 DR2 DR3 DR4 DR5 DR6 DR7 DR8 DR9 DR10 DR11 DR12 DR13 DR14 DR15 DR16 DEAD SIZE DOC VIS ERR LIT KNOB COMPAT NAME PERF RACE GAP DRIFT'.split(): probs.append(('code',r['concept'],f['at'],f['code']))
        if f['severity'] not in ('defect','drift','smell'): probs.append(('sev',r['concept'],f['at']))
        f['others']=[x for x in f['others'] if x!=f['at']]
        f['concept']=r['concept']
    for kk in ('status','owner_now','owner_should','enforce'):
        if r[kk] in ('?','',None): probs.append(('field-'+kk,r['concept']))
    if r['status'] not in ('single','multi-same','multi-differ','no-owner'): probs.append(('status',r['concept'],r['status']))
    if r['status']=='multi-differ' and not r['differences']: probs.append(('nodiff',r['concept']))
    for d in r['differences']:
        if len(d.get('answers',[]))<2: probs.append(('badiff',r['concept'],d['input'][:60]))
for r in out:
    ss=set(r['sources'])
    for f in r['findings']: ss|=set(f.get('src',[]))
    r['sources']=sorted(ss)
with open('../ledger-g10-tests.jsonl','w') as fo:
    for r in out: fo.write(json.dumps(r,ensure_ascii=False)+'\n')
json.dump(probs,open('probs.json','w'),indent=0)
print(collections.Counter(r['status'] for r in out), sum(len(r['findings']) for r in out), 'probs',len(probs), collections.Counter(p[0] for p in probs))
