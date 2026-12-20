import json,glob,collections,re,os,bisect
os.chdir('/private/tmp/claude-503/s/086674814698/scratchpad/inv')
G='g12'
canon={};cdef={}
for l in open('final/canon.tsv'):
    p=l.rstrip('\n').split('\t')
    canon[p[0].strip()]=(p[1],p[2]); 
    if p[2]==G: cdef.setdefault(p[1],p[3] if len(p)>3 else '')
MINE=set(cdef)
def cn(c):
    if not isinstance(c,str): return None
    x=canon.get(c.strip()); return x[0] if x and x[1]==G else None
def known(c):
    return isinstance(c,str) and c.strip() in canon
def norm(p):
    p=p.strip().strip('`')
    p=re.sub(r'^\./','',p)
    parts=[]
    for s in p.split('/'):
        if s=='..' and parts: parts.pop()
        elif s!='.': parts.append(s)
    return '/'.join(parts)
def jl(f):
    for i,l in enumerate(open(f)):
        l=l.strip()
        if not l: continue
        try: yield i,json.loads(l)
        except Exception: pass
B=collections.defaultdict(lambda:{'rows':[],'impl':[],'multi':[],'findings':[],'raw':set(),'sources':set(),'notes':[],'spec':[]})
# function index from p1 rows (all)
idx=collections.defaultdict(list)
allrows=[]
for f in sorted(glob.glob('p1/*.jsonl'))+sorted(glob.glob('close/*.rows.jsonl')):
    if f.endswith('findings.jsonl'): continue
    b=os.path.basename(f).replace('.jsonl','')
    for i,r in jl(f):
        if isinstance(r,dict) and not r.get('file') and isinstance(r.get('id'),str):
            mm=re.match(r'((?:crates|packs|spec|tests|scripts|design|docs|\.github)[^\s:]*):(\d+)',r['id'])
            if mm: r['file']=mm.group(1); r['line']=int(mm.group(2))
        if isinstance(r,dict) and r.get('item') and not r.get('file'):
            c=cn(r.get('concept'))
            if c:
                B[c]['spec'].append(r['item']); B[c]['raw'].add(r['concept']); B[c]['sources'].add('p1/%s:%s'%(b,r['item']))
            continue
        if not isinstance(r,dict) or not r.get('file'): continue
        if r.get('verdict')=='refuted': continue
        fl=norm(r['file']); ln=r.get('line') or 0
        sid=('p1/%s:%s'%(b,r.get('id',i)) if f.startswith('p1') else 'close/%s:%d'%(b,i))
        idx[fl].append((ln,r.get('concept'),sid,r.get('label') or r.get('type') or ''))
        c=cn(r.get('concept'))
        if c:
            B[c]['rows'].append(dict(at='%s:%s'%(fl,ln),kind=r.get('kind'),label=r.get('label') or r.get('type'),same_as=[norm(s) for s in r.get('same_as') or []],rules=r.get('rules'),note=r.get('note'),family=r.get('family'),src=sid,raw=r['concept']))
            B[c]['raw'].add(r['concept']); B[c]['sources'].add(sid)
for k in idx: idx[k].sort(key=lambda x:x[0])
def place(at):
    m=re.match(r'([^\s:]+):(\d+)',norm(at) if at else '')
    if not m: return None
    fl,ln=m.group(1),int(m.group(2))
    L=idx.get(fl)
    if not L: return None
    j=bisect.bisect_right([x[0] for x in L],ln)-1
    if j<0: return None
    return L[j]
def addf(c,f,sid,how):
    f=dict(f); f['_src']=sid; f['_how']=how
    B[c]['findings'].append(f); B[c]['sources'].add(sid)
orph=[]
def route(f,sid):
    c=cn(f.get('concept'))
    if c: addf(c,f,sid,'concept'); return
    if f.get('concept') and known(f.get('concept')): return  # other group
    p=place(f.get('at',''))
    if p and cn(p[1]): addf(cn(p[1]),f,sid,'placed:'+p[2]); return
# p1 findings
for f in sorted(glob.glob('p1/*.findings.jsonl'))+sorted(glob.glob('close/*.findings.jsonl')):
    b=os.path.basename(f).replace('.findings.jsonl','')
    pre='p1' if f.startswith('p1') else 'close'
    for i,r in jl(f):
        route(r,'%s/%s.f:%d'%(pre,b,i))
# fam
refuted=collections.defaultdict(set); unsure=collections.defaultdict(set)
for f in sorted(glob.glob('ver/g*.json')):
    g=os.path.basename(f)[:3]; v=json.load(open(f))
    for x in v['verdicts']:
        m=re.match(r'\s*([A-Za-z]+)(\d+)',x['claim']) or re.match(r'\s*([A-Za-z]+)\[(\d+)\]',x['claim'])
        if m and x['verdict']=='refuted': refuted[g].add(m.group(1).upper()[0]+m.group(2))
        if m and x['verdict']=='unsure': unsure[g].add(m.group(1).upper()[0]+m.group(2))
    for i,m in enumerate(v.get('missed',[])):
        if isinstance(m,dict): route(m,'ver/%s:missed%d'%(g,i)); continue
        mm=re.search(r'(crates/[^\s:]+|packs/[^\s:]+|spec/[^\s:]+):(\d+)',m)
        mc=re.match(r'\s*([A-Z0-9/]+)\b',m); code=mc.group(1) if mc else ''
        fake={'code':code,'at':'%s:%s'%(mm.group(1),mm.group(2)) if mm else '','what':m}
        c=None
        p=place(fake['at']) if mm else None
        if p and cn(p[1]): addf(cn(p[1]),fake,'ver/%s:missed%d'%(g,i),'placed:'+p[2])
        elif G in f: orph.append(('ver/%s:missed%d'%(g,i),m))
for f in sorted(glob.glob('fam/g*.json')):
    g=os.path.basename(f)[:3]; d=json.load(open(f))
    for i,c in enumerate(d.get('concepts',[])):
        k=cn(c.get('concept'))
        if not k: continue
        for s in c.get('implementations',[]):
            B[k]['impl'].append((s,'fam/%s:C%d'%(g,i)))
        B[k]['raw'].add(c['concept']); B[k]['sources'].add('fam/%s:C%d'%(g,i))
    for i,c in enumerate(d.get('multi',[])):
        sid='fam/%s:M%d'%(g,i)
        k=cn(c.get('concept'))
        if not k: continue
        c=dict(c); c['_ref']='M%d'%i in refuted[g]; c['_unsure']='M%d'%i in unsure[g]
        B[k]['multi'].append((c,sid)); B[k]['raw'].add(c['concept']); B[k]['sources'].add(sid)
    for i,x in enumerate(d.get('findings',[])):
        if 'F%d'%i in refuted[g]: continue
        route(x,'fam/%s:F%d'%(g,i))
# conv
for f in sorted(glob.glob('conv/fresh-r*.json')):
    b=os.path.basename(f)[:-5]
    for i,x in enumerate(json.load(open(f))['fresh']):
        if x.get('verdict')=='refuted': continue
        k=cn(x.get('concept'))
        if k:
            B[k]['notes'].append(('conv/%s:%d'%(b,i),x)); B[k]['sources'].add('conv/%s:%d'%(b,i))
# close items
for f in sorted(glob.glob('close/*.items.jsonl')):
    b=os.path.basename(f).replace('.items.jsonl','')
    for i,x in jl(f):
        k=cn(x.get('item')) or cn(x.get('concept'))
        if k: B[k]['notes'].append(('close/%s.i:%d'%(b,i),x)); B[k]['sources'].add('close/%s.i:%d'%(b,i))
# close ver missed
for f in sorted(glob.glob('close/*.ver.json')):
    b=os.path.basename(f).replace('.ver.json','')
    v=json.load(open(f))
    for i,m in enumerate(v.get('missed',[])):
        if isinstance(m,dict): route(m,'close/%s.ver:missed%d'%(b,i))
out={k:{'def':cdef[k],'rows':v['rows'],'impl':v['impl'],'multi':v['multi'],'findings':v['findings'],'raw':sorted(v['raw']),'sources':sorted(v['sources']),'notes':v['notes'],'spec':v['spec']} for k,v in B.items()}
for k in MINE:
    if k not in out: out[k]={'def':cdef[k],'rows':[],'impl':[],'multi':[],'findings':[],'raw':[],'sources':[],'notes':[],'spec':[]}
json.dump(out,open('final/g12w/bundles.json','w'),indent=1,default=list)
json.dump(orph,open('final/g12w/orph.json','w'),indent=1)
print(len(MINE),len(out),'orph',len(orph))
print('refuted g05',sorted(refuted['g05']),'unsure',sorted(unsure['g05']))
