import json,re,collections,os,sys
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from diffs import conv
os.chdir(os.path.dirname(os.path.abspath(__file__)))
b=json.load(open('bundles.json'))
man=json.load(open('manual.json')) if os.path.exists('manual.json') else {}
cmap=json.load(open('../../close/codes-map.json'))
FAMFIX={'sdk':'sdk','session':'hooks-session','servers':'servers','extensions':'extensions','other':'other','pack-data':'pack-data'}
VOC=set('DUP INV1 INV2 INV3 INV4 INV5 INV6 INV7 INV8 DR1 DR2 DR3 DR4 DR5 DR6 DR7 DR8 DR9 DR10 DR11 DR12 DR13 DR14 DR15 DR16 DEAD SIZE DOC VIS ERR LIT KNOB COMPAT NAME PERF RACE GAP DRIFT'.split())
KV={'owner','delegate','copy','local','glue','dead','test'}
KM={'other':'local','rule':'owner','pack':'owner','policy':'owner','tool':'owner','manifest':'owner','ecosystem':'owner','doc':'local','script':'local','ci':'local','arch':'local'}
def norm(p):
    p=(p or '').strip().strip('`')
    out=[]
    for s in p.split('/'):
        if s=='..' and out: out.pop()
        elif s not in ('.',''): out.append(s)
    p='/'.join(out)
    m=re.match(r'^(.*?):(\d+)(?::\d+)?(?:-\d+)?$',p)
    if m: p='%s:%s'%(m.group(1),m.group(2))
    return p
def kind(s):
    mm=re.search(r'\b(owner|copy|delegate|dead|glue|test)\b',s or '')
    if mm: return mm.group(1)
    k=(s or '').split()[0] if s else ''
    k=k.lower().strip('(),')
    return k if k in KV else KM.get(k,'local' if k else 'local')
def gapof(src):
    m=re.match(r'close/c(\d\d)',src)
    if m: return 'G%d'%int(m.group(1))
    if src.startswith('conv/'): return 'G1'
    return 'G2'
def crate_mod(at):
    m=re.match(r'crates/([^/]+)/src/(.*)\.rs',at.split(':')[0])
    if not m: return at.split(':')[0]
    cr=m.group(1).replace('-','_'); mod=m.group(2)
    mod=re.sub(r'/(mod|lib|main)$','',mod); mod=re.sub(r'^(lib|main)$','',mod)
    return cr+('::'+mod.replace('/','::') if mod else '')
out=[];orph=[]
REFUTED_M={'fam/g09:M54','fam/g09:M50'}
REFUTED_DIFF=('`$x` in a TypeScript type alias head','`forge activate` / `forge statusline`','CRLF `RUN a')
stats=collections.Counter()
for k in sorted(b):
    v=b[k]; M=dict(man.get(k,{}))
    for a,bb in (('on','owner_now'),('st','status'),('os','owner_should'),('enf','enforce'),('diffs','differences'),('add','add_impl'),('patch','patch_findings')):
        if a in M: M[bb]=M.pop(a)
    v=dict(v); v['multi']=[(m,s_) for m,s_ in v['multi'] if not (s_ in REFUTED_M)]
    imp=collections.OrderedDict(); pri={}
    def put(at,kd,p):
        at=norm(at)
        if not re.search(r':\d+$',at): return
        if at not in imp or p>pri[at]: imp[at]=kd; pri[at]=p
    for r in v['rows']: put(r['at'],kind(r['kind']),1 if r['src'].startswith('p1') else 3)
    for s,_ in v['impl']: put(s.split()[0],kind(s.split(None,1)[1] if len(s.split())>1 else ''),2)
    for m,_ in v['multi']:
        for s in m['implementations']: put(s.split()[0],kind(s.split(None,1)[1] if len(s.split())>1 else ''),4)
    for at,kd in M.get('kinds',{}).items(): imp[norm(at)]=kd; pri[norm(at)]=9
    for at in M.get('drop_impl',[]): imp.pop(norm(at),None)
    for at,kd in M.get('add_impl',{}).items(): imp[norm(at)]=kd
    if not imp:
        for f in v['findings']:
            a=norm(f.get('at','') or ('%s:%s'%(f['file'],f.get('line') or 1) if f.get('file') else ''))
            if re.search(r':\d+$',a) and not a.startswith(('design/','spec/','docs/','ARCH')): put(a,'local',0)
            for o in f.get('others') or []:
                o=norm(o)
                if re.search(r':\d+$',o) and not o.startswith(('design/','spec/','docs/','ARCH')): put(o,'local',0)
    impls=[{'at':a,'kind':kd} for a,kd in sorted(imp.items())]
    nontest=[i for i in impls if i['kind']!='test']
    owners=[i for i in impls if i['kind']=='owner']
    copies=[i for i in impls if i['kind']=='copy']
    ofiles=set(i['at'].split(':')[0] for i in owners)
    mul=[m for m,_ in v['multi']]
    # owner_now
    on=None
    for m in mul:
        mm=re.match(r'\s*(crates/\S+?:\d+)',m.get('owner_now',''))
        if mm: on=norm(mm.group(1)); break
        if m.get('owner_now','').startswith('none'): on='none'
    if on is None:
        if len(ofiles)==1:
            cand=[o for o in owners]
            on=cand[0]['at']
            # prefer non-line-1 item
            for o in cand:
                if not o['at'].endswith(':1'): on=o['at']; break
        elif not owners:
            cand=[i for i in impls if i['kind'] in ('local','glue','copy','dead')] or [i for i in impls if i['kind']=='test']
            files=set(i['at'].split(':')[0] for i in cand)
            on=cand[0]['at'] if len(files)==1 and not [i for i in impls if i['kind']=='copy' and len(impls)>1] else 'none'
            if on!='none': owners=[{'at':on,'kind':'owner'}]; ofiles={on.split(':')[0]}
        else: on='?'
    on=M.get('owner_now',on)
    # status
    st=M.get('status')
    if not st:
        if on=='none' and not owners: st='no-owner'
        elif not copies and len(ofiles)<=1: st='single'
        elif mul:
            diffs=[conv(d) for m in mul for d in m.get('differences',[]) if not str(d).startswith(REFUTED_DIFF)]
            st='multi-same' if all(d is None for d in diffs) else 'multi-differ'
        else: st='?'
    # differences
    diffs=M.get('differences')
    if diffs is None:
        diffs=[]
        for m in mul:
            for d in m.get('differences',[]):
                if str(d).startswith(REFUTED_DIFF): continue
                c=conv(d)
                if c and c not in diffs: diffs.append(c)
    if st=='single' or st=='multi-same': diffs=M.get('differences',[]) if st=='multi-same' else []
    # owner_should
    osh=M.get('owner_should')
    if not osh:
        osh=crate_mod(on) if on not in ('none','?') else '?'
    enf=M.get('enforce')
    if not enf:
        for m in mul:
            if m.get('enforce'): enf=m['enforce']; break
    if not enf:
        enf={'single':'single owner: keep its helpers private (pub(crate) at most) so callers go through %s; a CI DUP pattern on its literals'%(on),
             'no-owner':'?'}.get(st,'?')
    # findings
    fs={}
    for f in v['findings']:
        if f['_src'] in M.get('drop_findings',[]): continue
        if f.get('code')=='DUP' and norm(f.get('at','')) in M.get('drop_dup_at',[]): continue
        if not f.get('at') and f.get('file'): f=dict(f); f['at']='%s:%s'%(f['file'],f.get('line') or 1)
        if not f.get('what') and f.get('summary'): f=dict(f); f['what']=f['summary']
        code=f.get('code','')
        code=cmap.get(code,code)
        if code not in VOC:
            cc=re.split(r'[/ ]',code)[0]; code=cmap.get(cc,cc)
        at=norm(f.get('at',''))
        key=(code,at)
        sev=(f.get('severity') or '').lower()
        rec={'code':code,'family':FAMFIX.get(f.get('family'),f.get('family')) or 'cli-composition','concept':k,'at':at,'others':[norm(o) for o in (f.get('others') or [])],'what':f.get('what',''),'evidence':f.get('evidence',''),'severity':sev,'input':f.get('input',''),'verdict':'confirmed','gap':gapof(f['_src']),'src':[f['_src']]}
        if key in fs:
            o=fs[key]; o['src'].append(f['_src'])
            for x in rec['others']:
                if x not in o['others']: o['others'].append(x)
            if not o['input'] and rec['input']: o['input']=rec['input']
            if not o['evidence'] and rec['evidence']: o['evidence']=rec['evidence']
            if {'defect':3,'drift':2,'smell':1}.get(sev,0)>{'defect':3,'drift':2,'smell':1}.get(o['severity'],0): o['severity']=sev
        else: fs[key]=rec
    for f in M.get('findings',[]):
        f=dict(f); f.setdefault('concept',k); f.setdefault('verdict','confirmed'); f.setdefault('family','cli-composition'); f['at']=norm(f['at']); f['others']=[norm(o) for o in f.get('others',[])]
        key=(f['code'],f['at'])
        if key in fs:
            for kk,vv in f.items():
                if kk=='src': fs[key]['src']+=vv
                else: fs[key][kk]=vv
        else: fs[key]=f
    for key,f in M.get('patch_findings',{}).items():
        for kk in list(fs):
            if '%s %s'%kk==key: fs[kk].update(f)
        assert any('%s %s'%kk==key for kk in fs), key
    fl=list(fs.values())
    srcs=sorted(set(v['sources'])|set(s for f in fl for s in f.get('src',[])))
    famc=collections.Counter(r['family'] for r in v['rows'] if r.get('family'))
    fam=M.get('family') or (famc.most_common(1)[0][0] if famc else 'cli-composition')
    rec={'concept':k,'definition':M.get('definition',v['def']),'family':fam,'implementations':impls,'owner_now':on,'owner_should':osh,'status':st,'differences':diffs,'findings':fl,'enforce':enf,'sources':srcs}
    if v['spec']: rec['spec_items']=sorted(set(v['spec']))
    if v['raw']: rec['merged_names']=[x for x in v['raw'] if x!=k]
    stats[st]+=1
    out.append(rec)
with open('../ledger-g09-code-cli.jsonl','w') as f:
    for r in out: f.write(json.dumps(r,ensure_ascii=False)+'\n')
print(stats, sum(len(r['findings']) for r in out))
q=[r['concept'] for r in out if r['status']=='?' or r['owner_now']=='?' or r['owner_should']=='?' or r['enforce']=='?']
json.dump(q,open('todo.json','w'),indent=0); print('todo',len(q))
