import os, re, json, collections, sys
sys.path.insert(0,'/private/tmp/claude-503/s/086674814698/scratchpad/inv/c08')
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui'; os.chdir(R)
exec(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/c08/scan.py').read().split("crates=sorted")[0])
items=json.load(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/c08/items_raw.json'))
cr=lambda c: c.replace('-','_')
table=collections.defaultdict(list)
for it in items:
    table[(cr(it['crate']),tuple(it['mod']+[it['name']]))].append(it['id'])
bymod=collections.defaultdict(list)
for it in items: bymod[(cr(it['crate']),tuple(it['mod']))].append(it)
# resolve use targets internal
for it in items:
    if it['kind']!='use': continue
    t=it['target']; m=it['mod']; c=cr(it['crate'])
    if t[0]=='crate': ab=t[1:]
    elif t[0]=='self': ab=m+t[1:]
    elif t[0]=='super':
        mm=list(m); tt=list(t)
        while tt and tt[0]=='super': mm=mm[:-1]; tt=tt[1:]
        ab=mm+tt
    elif t[0].startswith('forge_') : it['ext']=t; continue
    else: ab=m+t
    it['abs']=ab
    ids=table.get((c,tuple(ab)))
    if ids: it['resolves']=ids
def owner(f):
    p=f.split('/'); c=p[1]
    if p[2]=='src':
        if len(p)>3 and p[3]=='bin': return c,'bin'
        if p[3]=='main.rs' or not os.path.exists(f'crates/{c}/src/lib.rs'): return c,'bin'
        return c,'lib'
    return c,p[2]
files=[]
for root,ds,fs in os.walk('crates'):
    for f in fs:
        if f.endswith('.rs'): files.append(os.path.join(root,f))
files.sort()
used=collections.defaultdict(set)  # id -> set of (crate,target,file)
def mark(ref, who, depth=0):
    c=ref[0]; segs=ref[1:]
    for k in range(1,len(segs)+1):
        for iid in table.get((c,tuple(segs[:k])),[]):
            if who in used[iid]: continue
            used[iid].add(who)
            it=items[iid]
            if it.get('resolves') and depth<5:
                for r in it['resolves']:
                    rr=items[r]; mark([cr(rr['crate'])]+rr['mod']+[rr['name']], who+('via:'+it['crate']+'::'+'::'.join(it['mod']+[it['name']]),), depth+1)
            if it['kind']=='use' and it.get('ext') and depth<5:
                pass

def moddir(f):
    b=os.path.basename(f); d=os.path.dirname(f)
    return d if b in ('main.rs','lib.rs','mod.rs') else os.path.join(d,b[:-3])
def parentfile(f):
    b=os.path.basename(f); d=os.path.dirname(f)
    if b in ('main.rs','lib.rs','mod.rs'):
        pd=os.path.dirname(d)
    else: pd=d
    # parent module is the file whose moddir == the dir containing f's module decl
    base = d if b not in ('main.rs','lib.rs','mod.rs') else os.path.dirname(d)
    target = d if b not in ('main.rs','lib.rs','mod.rs') else d
    # f declared in module whose moddir is dirname(f) (for x.rs) or dirname(d) (for mod.rs)
    md = os.path.dirname(f) if b not in ('mod.rs',) else os.path.dirname(d)
    for cand in (md+'.rs', md+'/mod.rs', md+'/main.rs', md+'/lib.rs'):
        if os.path.exists(cand) and cand!=f: return cand
    return None
def crate_root(f):
    p=f.split('/')
    if p[2]=='src':
        if len(p)>4 and p[3]=='bin': return f
        for r in ('lib.rs','main.rs'):
            if os.path.exists('/'.join(p[:3])+'/'+r): return '/'.join(p[:3])+'/'+r
    if p[2]=='tests':
        if len(p)==4: return f
        return '/'.join(p[:4])+'/main.rs'
    return f
def local_file(f, segs):
    if segs[0]=='crate': cur=crate_root(f); segs=segs[1:]
    elif segs[0]=='super':
        cur=f
        while segs and segs[0]=='super':
            cur=parentfile(cur); segs=segs[1:]
            if cur is None: return None
    elif segs[0]=='self': cur=f; segs=segs[1:]
    else: cur=f
    for sg in segs:
        d=moddir(cur); nxt=None
        for cand in (d+'/'+sg+'.rs', d+'/'+sg+'/mod.rs'):
            if os.path.exists(cand): nxt=cand
        if nxt is None: return None
        cur=nxt
    return cur
direct={}
for f in files:
    s=strip(open(f).read())
    alias={}; globs=[]; refs=[]; lglobs=[]
    for m in re.finditer(r'\buse\s+(::)?((?:\w+)[^;]*);',s):
        for segs,al in expand_use(m.group(2),[]):
            if not segs: continue
            if segs[0].startswith('forge_'):
                if segs[-1]=='*': globs.append(segs[:-1]); refs.append(segs[:-1]); continue
                refs.append(segs)
                if al: alias[al]=segs
            elif segs[0] in ('super','crate','self') and segs[-1]=='*':
                lf=local_file(f,segs[:-1])
                if lf: lglobs.append(lf)
    direct[f]=(alias,globs,refs,lglobs,s)
memo={}
def eff(f,seen=()):
    if f in memo: return memo[f]
    alias,globs,_,lg,_=direct[f]; A=dict(); G=list()
    for l in lg:
        if l in seen or l not in direct: continue
        a2,g2=eff(l,seen+(f,)); A.update(a2); G+=g2
    A.update(alias); G+=globs
    memo[f]=(A,G); return A,G
crate_names=[cr(x) for x in os.listdir('crates')]
for f in files:
    oc,ot=owner(f)
    _,_,refs0,_,s=direct[f]
    alias,globs=eff(f)
    refs=list(refs0)
    for m in re.finditer(r'(?<![\w:])(forge_\w+(?:\s*::\s*\w+)+)',s):
        refs.append([x.strip() for x in m.group(1).split('::')])
    for al,segs in alias.items():
        for m in re.finditer(r'(?<![\w:])'+re.escape(al)+r'((?:\s*::\s*\w+)+)',s):
            refs.append(segs+[x.strip() for x in m.group(1).split('::') if x.strip()])
        if re.search(r'(?<![\w:])'+re.escape(al)+r'\b',re.sub(r'//[^\n]*','',open(f).read())): refs.append(segs)
    raw=open(f).read(); rawc=re.sub(r'//[^\n]*','',raw); words=set(re.findall(r'\b\w+\b',rawc))
    for g in globs:
        for it in bymod.get((g[0],tuple(g[1:])),[]):
            if it['name'] in words: refs.append(g+[it['name']])
    for r in refs:
        c=r[0]
        if c not in crate_names: continue
        defc=c.replace('_','-')
        if oc==defc and ot=='lib': continue
        mark(r,(oc,ot,f))
out={}
for it in items:
    us=used.get(it['id'],set())
    out[it['id']]=sorted(set((u[0],u[1],u[2]) + ((u[3],) if len(u)>3 else ()) for u in us))
json.dump(out,open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/c08/used.json','w'))
json.dump(items,open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/c08/items.json','w'))
n0=[it for it in items if not out[it['id']]]
print(len(items),len(n0)); print(collections.Counter(i['crate'] for i in n0))
