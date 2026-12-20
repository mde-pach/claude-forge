import json,re,collections,os,sys,linecache,glob
os.chdir(os.path.dirname(os.path.abspath(__file__)))
from diffs import conv
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/'
b=json.load(open('bundles.json')); X=json.load(open('specidx.json'))
man=json.load(open('manual.json')) if os.path.exists('manual.json') else {}
cmap=json.load(open('../../close/codes-map.json'))
VOC=set('DUP INV1 INV2 INV3 INV4 INV5 INV6 INV7 INV8 DR1 DR2 DR3 DR4 DR5 DR6 DR7 DR8 DR9 DR10 DR11 DR12 DR13 DR14 DR15 DR16 DEAD SIZE DOC VIS ERR LIT KNOB COMPAT NAME PERF RACE GAP DRIFT'.split())
KV={'owner','delegate','copy','local','glue','dead','test'}
KM={'other':'local','rule':'owner','pack':'owner','policy':'owner','tool':'owner','manifest':'owner','ecosystem':'owner','doc':'owner','script':'owner','ci':'owner','arch':'owner','spec':'owner'}
# spec item -> spec line
SPEC={}
for f in sorted(glob.glob(R+'spec/*.md')):
    for i,l in enumerate(open(f),1):
        m=re.match(r'\s*-\s+\*\*(\d\d\.\d+)\*\*',l)
        if m: SPEC[m.group(1)]='spec/%s:%d'%(os.path.basename(f),i)
def norm(p):
    p=(p or '').strip().strip('`')
    out=[]
    for s in p.split('/'):
        if s=='..' and out: out.pop()
        elif s not in ('.',''): out.append(s)
    p='/'.join(out)
    m=re.match(r'^(.*?):(\d+)(?::\d+)?(?:-\d+)?$',p)
    if m: p='%s:%s'%(m.group(1),max(1,int(m.group(2))))
    return p
def specref(s):
    # 'spec/11-outputs-and-cli.md (11.26: ...)' -> spec line
    m=re.match(r'(spec/[^\s:]+)',s)
    if not m: return None
    it=re.search(r'\((\d\d\.\d+)',s)
    if it and it.group(1) in SPEC: return SPEC[it.group(1)]
    return m.group(1)+':1'
def pathref(s):
    s=s.strip()
    m=re.match(r'([A-Za-z0-9_.\-/]+\.[A-Za-z0-9]+)(?::(\d+))?',s)
    if not m: return None
    if m.group(1).startswith('spec/'): return specref(s)
    return norm('%s:%s'%(m.group(1),m.group(2) or 1))
def kind(s):
    k=(s or '').split()[0] if s else ''
    k=k.lower().strip('(),')
    return k if k in KV else KM.get(k,'local')
ITEM=re.compile(r'\s*(pub(\([^)]*\))?\s+)?(async\s+)?(fn|struct|enum|const|static|impl|trait|mod|type)\s')
def encl(at):
    f,l=at.rsplit(':',1); l=int(l)
    s0=linecache.getline(R+f,l)
    if s0.strip().startswith('///') or s0.strip().startswith('#['):
        for i in range(l,l+40):
            s=linecache.getline(R+f,i)
            if not s: break
            m=ITEM.match(s)
            if m: return i,m.group(4)
            if not (s.strip().startswith('///') or s.strip().startswith('#[') or s.strip().startswith('//')): break
    for i in range(l,max(0,l-300),-1):
        s=linecache.getline(R+f,i)
        m=re.match(r'\s*(pub(\([^)]*\))?\s+)?(async\s+)?(fn|struct|enum|const|static|impl|trait|mod|type)\s',s)
        if m: return i,m.group(4)
        if i<l and re.match(r'^\}',s): break
    return l,'doc'
def gapof(src):
    m=re.match(r'close/c(\d\d)',src)
    if m: return 'G%d'%int(m.group(1))
    if src.startswith('conv/'): return 'G1'
    return 'G2'
def crate_mod(at):
    p=at.split(':')[0]
    m=re.match(r'crates/([^/]+)/src/(.*)\.rs',p)
    if not m: return p
    cr=m.group(1).replace('-','_'); mod=m.group(2)
    mod=re.sub(r'/(mod|lib|main)$','',mod); mod=re.sub(r'^(lib|main)$','',mod)
    return cr+('::'+mod.replace('/','::') if mod else '')
SEVR={'defect':3,'drift':2,'smell':1}
out=[];stats=collections.Counter()
for k in sorted(b):
    v=b[k]; M=man.get(k,{})
    imp=collections.OrderedDict(); pri={}
    def put(at,kd,p):
        if not at: return
        at=norm(at)
        if not re.search(r':\d+$',at): return
        if at.startswith('spec/'): return
        if at not in imp or p>pri[at]: imp[at]=kd; pri[at]=p
    for r in v['rows']: put(r['at'],kind(r['kind']),1 if r['src'].startswith('p1') else 3)
    for s,_ in v['impl']: put(pathref(s),kind(s.split(None,1)[1] if len(s.split())>1 else ''),2)
    mul=[m for m,_ in v['multi'] if not m.get('_ref')]
    for m in mul:
        for s in m['implementations']: put(pathref(s),'copy' if len(m['implementations'])>1 else 'owner',4)
    # spec citations
    cites=[]
    for it in v['spec']:
        for a in X['src'].get(it,[]):
            ln,t=encl(a); f=a.rsplit(':',1)[0]
            if t=='doc' and int(a.rsplit(':',1)[1])<=20: ln=1
            raw=linecache.getline(R+f,int(a.rsplit(':',1)[1])).strip()
            cites.append(('%s:%d'%(f,ln),t,0 if raw.startswith('//') else 2))
        for a in X['tests'].get(it,[]): put(a,'test',0)
    sc=collections.Counter(c[0].split(':')[0] for c in cites)
    best=None;bs=-1
    for at,t,bonus in cites:
        s=bonus+{'fn':3,'impl':2,'struct':2,'enum':2,'const':1,'static':1,'type':1}.get(t,0)+sc[at.split(':')[0]]
        if s>bs: best,bs=at,s
    for at,t,_ in cites: put(at,'owner' if at==best else 'delegate',0)
    for at,kd in M.get('kinds',{}).items(): imp[norm(at)]=kd; pri[norm(at)]=9
    for at in M.get('drop_impl',[]): imp.pop(norm(at),None)
    for at,kd in M.get('add_impl',{}).items(): imp[norm(at)]=kd
    if not imp and not v['spec']:
        for f in v['findings']:
            a=norm(f.get('at','') or ('%s:%s'%(f['file'],f.get('line') or 1) if f.get('file') else ''))
            if re.search(r':\d+$',a) and not a.startswith(('spec/','ARCH')): put(a,'owner',0)
    impls=[{'at':a,'kind':kd} for a,kd in sorted(imp.items())]
    owners=[i for i in impls if i['kind']=='owner']
    copies=[i for i in impls if i['kind']=='copy']
    # owner_now
    on=M.get('owner_now')
    if not on:
        for m in mul:
            mm=re.match(r'\s*((?:crates|scripts|docs|\.github|packs|tests|npm|python)/\S+?:\d+)',m.get('owner_now',''))
            if mm: on=norm(mm.group(1)); break
            if m.get('owner_now','').lower().startswith('none'): on='none'; break
    if not on:
        if owners: on=best if best and best in imp and imp[best]=='owner' else owners[0]['at']
        else: on='none'
    st=M.get('status')
    if not st:
        if on=='none': st='no-owner'
        elif mul:
            ds=[conv(d) for m in mul for d in m.get('differences',[])]
            st='multi-same' if all(d is None for d in ds) else 'multi-differ'
        elif copies: st='multi-same'
        else: st='single'
    diffs=M.get('differences')
    if diffs is None:
        diffs=[]
        for m in mul:
            for d in m.get('differences',[]):
                c=conv(d)
                if c and c not in diffs: diffs.append(c)
        if st!='multi-differ': diffs=[]
    osh=M.get('owner_should')
    if not osh:
        osh=crate_mod(on) if on!='none' else '?'
    enf=M.get('enforce')
    if not enf:
        for m in mul:
            if m.get('enforce'): enf=m['enforce']; break
    tests=[i['at'] for i in impls if i['kind']=='test']
    if not enf:
        if on=='none': enf='?'
        elif on.startswith('crates/'):
            enf='one owner (%s): the deciding function stays private to its module (pub(crate) at most); %s'%(osh,('the spec test %s pins it'%tests[0].split('/')[-1] if tests else 'a test named for the spec item pins it'))
        else:
            enf='the file %s is the one place; CI runs it'%on.split(':')[0]
    fs={}
    for f in v['findings']:
        if f['_src'] in M.get('drop_findings',[]): continue
        if not f.get('at') and f.get('file'): f=dict(f); f['at']='%s:%s'%(f['file'],f.get('line') or 1)
        if not f.get('what') and f.get('summary'): f=dict(f); f['what']=f['summary']
        code=f.get('code','') or ''
        code=cmap.get(code,code)
        if code not in VOC:
            cc=re.split(r'[/ ]',code)[0]; code=cmap.get(cc,cc)
        at=f.get('at','') or ''
        if at.startswith('spec/'): at=specref(at) or at
        else: at=norm(at) if at else ''
        if not re.search(r':\d+$',at) and at: at=at+':1'
        sev=(f.get('severity') or '').lower()
        others=[]
        for o in f.get('others') or []:
            o=str(o); p=specref(o) if o.startswith('spec/') else (pathref(o) or o)
            if p not in others: others.append(p)
        rec={'code':code,'family':f.get('family') or 'docs-ci','concept':k,'at':at,'others':others,'what':f.get('what',''),'evidence':f.get('evidence',''),'severity':sev,'input':f.get('input',''),'verdict':'confirmed','gap':gapof(f['_src']),'src':[f['_src']]}
        # dedup: same code & place; also same code, same file & same what prefix
        key=(code,at)
        alt=None
        for kk,o in fs.items():
            if kk[0]==code and kk[1].split(':')[0]==at.split(':')[0] and (o['what'][:60]==rec['what'][:60] or not rec['what'] or not o['what']):
                alt=kk;break
        if key not in fs and alt: key=alt
        if key in fs:
            o=fs[key]; o['src'].append(f['_src'])
            if o['at'].endswith(':1') and not at.endswith(':1'): o['at']=at
            for x in rec['others']:
                if x not in o['others']: o['others'].append(x)
            for fld in ('input','evidence','what'):
                if not o[fld] and rec[fld]: o[fld]=rec[fld]
            if SEVR.get(sev,0)>SEVR.get(o['severity'],0): o['severity']=sev
        else: fs[key]=rec
    for f in M.get('findings',[]):
        f=dict(f); f.setdefault('concept',k); f.setdefault('verdict','confirmed'); f.setdefault('family','docs-ci'); f['at']=norm(f['at']); f['others']=[norm(o) for o in f.get('others',[])]
        fs[(f['code'],f['at'])]=f
    for key,f in M.get('patch_findings',{}).items():
        hit=[kk for kk in fs if '%s %s'%kk==key]
        assert hit, (k,key,list(fs))
        for kk in hit: fs[kk].update(f)
    for key in M.get('del_findings',[]):
        hit=[kk for kk in fs if '%s %s'%kk==key]; assert hit,(k,key,list(fs))
        for kk in hit: del fs[kk]
    fl=list(fs.values())
    srcs=sorted(set(v['sources'])|set(s for f in fl for s in f.get('src',[])))
    famc=collections.Counter(r['family'] for r in v['rows'] if r.get('family'))
    fam=M.get('family') or (famc.most_common(1)[0][0] if famc else ('spec' if v['spec'] else 'docs-ci'))
    rec={'concept':k,'definition':M.get('definition',v['def']),'family':fam,'implementations':impls,'owner_now':on,'owner_should':osh,'status':st,'differences':diffs,'findings':fl,'enforce':enf,'sources':srcs}
    if v['spec']: rec['spec_items']=[{'item':it,'at':SPEC.get(it,'')} for it in sorted(set(v['spec']))]
    if v['raw']: rec['merged_names']=[x for x in v['raw'] if x!=k]
    if M.get('note'): rec['note']=M['note']
    elif not M.get('owner_now') and cites and on==best: rec['note']='owner read from the spec citations in code: the item whose comment or body cites the spec item and decides it; the other citing items are delegates'
    stats[st]+=1
    out.append(rec)
with open('../ledger-g12-spec-docs.jsonl','w') as f:
    for r in out: f.write(json.dumps(r,ensure_ascii=False)+'\n')
print(stats, sum(len(r['findings']) for r in out))
q=[r['concept'] for r in out if r['owner_now']=='none' or r['owner_should']=='?' or r['enforce']=='?']
json.dump(q,open('todo.json','w'),indent=0); print('todo',len(q))
