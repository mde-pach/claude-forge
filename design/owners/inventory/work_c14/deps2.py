import glob,re,os,collections,json,sys
S='/private/tmp/claude-503/s/086674814698/scratchpad/inv/work_c14'
def modpath(crate,f):
    rel=f[len(f'crates/{crate}/src/'):]
    if rel in('lib.rs','main.rs'): return ()
    if rel.startswith('bin/'): return None
    parts=rel[:-3].split('/')
    if parts[-1]=='mod': parts=parts[:-1]
    return tuple(parts)

def resolve(r,mods,reexp):
    t=None
    for k in range(len(r),-1,-1):
        if r[:k] in mods: t=r[:k];break
    if t is None: return None
    if len(r)>len(t):
        nm=r[len(t)]
        src=reexp.get((t,nm))
        if src is not None:
            for k in range(len(src),-1,-1):
                if src[:k] in mods: return src[:k]
    return t
out={}
for cdir in sorted(glob.glob('crates/*')):
    crate=os.path.basename(cdir)
    files=glob.glob(f'{cdir}/src/**/*.rs',recursive=True)
    mods={}
    for f in files:
        m=modpath(crate,f)
        if m is not None: mods[m]=f

    reexp={}
    for m,f in mods.items():
        txt=open(f).read()
        for mm in re.finditer(r'pub(?:\([a-z]+\))?\s+use\s+(self::|crate::|super::)?([^;]*);',txt,re.S):
            pre=mm.group(1) or 'self::'; body=mm.group(2)
            base = m if pre=='self::' else (() if pre=='crate::' else m[:-1])
            # flatten a::b::{X, Y as Z}
            def walk(prefix, b):
                b=b.strip()
                g=re.match(r'^(.*?)\{(.*)\}$',b,re.S)
                if g:
                    p2=[x for x in g.group(1).split('::') if x]
                    depth=0;cur='';parts=[]
                    for ch in g.group(2):
                        if ch=='{':depth+=1
                        if ch=='}':depth-=1
                        if ch==',' and depth==0: parts.append(cur);cur=''
                        else: cur+=ch
                    parts.append(cur)
                    for p in parts:
                        if p.strip(): walk(prefix+p2,p)
                else:
                    segs=[x.strip() for x in b.split(' as ')[0].split('::') if x.strip()]
                    name=b.split(' as ')[-1].split('::')[-1].strip()
                    full=tuple(prefix+segs)
                    reexp[(m,name)]=base+full[:-1]
            walk([],body)
    # inline mod blocks ignored
    edges=collections.defaultdict(set); ev=collections.defaultdict(list)
    for m,f in mods.items():
        txt=open(f).read()
        # strip comments
        lines=txt.split('\n')
        for i,l in enumerate(lines,1):
            s=l.split('//')[0] if not l.strip().startswith('//') else ''
            if not s: continue
            refs=[]
            for mm in re.finditer(r'\bcrate::((?:[a-z_][a-z0-9_]*::)*[A-Za-z_][A-Za-z0-9_]*)',s):
                refs.append(tuple(mm.group(1).split('::')))
            for mm in re.finditer(r'\b((?:super::)+)((?:[a-z_][a-z0-9_]*::)*[A-Za-z_][A-Za-z0-9_]*)',s):
                n=mm.group(1).count('super::')
                # base: module of file m; for mod.rs file m is the dir module
                base=m[:len(m)-n] if n<=len(m) else ()
                refs.append(base+tuple(mm.group(2).split('::')))
            # use crate::{a, b::{c}} groups
            for mm in re.finditer(r'\buse crate::\{([^;]*)',s):
                for part in re.findall(r'([a-z_][a-z0-9_]*)(?:::|\b)',mm.group(1)):
                    pass
            for r in refs:
                # deepest module prefix
                t=resolve(r,mods,reexp)
                if t is None or t==m: continue
                # ignore references to own ancestors (child->parent) handled separately
                edges[m].add(t); ev[(m,t)].append(f'{f}:{i}')
    # multi-line use crate::{...} blocks
    for m,f in mods.items():
        txt=open(f).read()
        for mm in re.finditer(r'use crate::\{(.*?)\};',txt,re.S):
            body=mm.group(1); line=txt[:mm.start()].count('\n')+1
            # top-level names in group
            depth=0;cur='';tops=[]
            for ch in body:
                if ch=='{': depth+=1
                if ch=='}': depth-=1
                if ch==',' and depth==0: tops.append(cur.strip()); cur=''
                else: cur+=ch
            tops.append(cur.strip())
            for t0 in tops:
                head=re.match(r'([a-z_][a-z0-9_]*(?:::[a-z_][a-z0-9_]*)*)',t0)
                if not head: continue
                r=tuple(head.group(1).split('::'))
                t=resolve(r,mods,reexp)
                if t is None or t==m: continue
                edges[m].add(t); ev[(m,t)].append(f'{f}:{line}')
    out[crate]={'mods':{'::'.join(k) or '(root)':v for k,v in mods.items()},'edges':{'::'.join(a) or '(root)':sorted('::'.join(b) or '(root)' for b in bs) for a,bs in edges.items()},'ev':{f"{'::'.join(a)}->{'::'.join(b)}":v[:3] for (a,b),v in ev.items()}}
json.dump(out,open(S+'/moddeps.json','w'),indent=0)
# sibling cycles
res=[]
for crate,d in out.items():
    E={tuple(a.split('::')) if a!='(root)' else ():set(tuple(b.split('::')) if b!='(root)' else () for b in bs) for a,bs in d['edges'].items()}
    mods=[tuple(k.split('::')) if k!='(root)' else () for k in d['mods']]
    parents=set(m[:-1] for m in mods if m)
    for p in parents:
        kids=sorted(set(m[len(p)] for m in mods if len(m)>len(p) and m[:len(p)]==p))
        # sibling graph: kid a -> kid b if any module under a references any module under b
        G=collections.defaultdict(set); W=collections.defaultdict(list)
        for a,bs in E.items():
            if len(a)>len(p) and a[:len(p)]==p:
                ka=a[len(p)]
                for b in bs:
                    if len(b)>len(p) and b[:len(p)]==p:
                        kb=b[len(p)]
                        if kb!=ka: G[ka].add(kb); W[(ka,kb)].append(('::'.join(a),'::'.join(b)))
        # find 2-cycles and SCCs
        idx={};low={};st=[];on=set();sccs=[];c=[0]
        def sc(v):
            idx[v]=low[v]=c[0];c[0]+=1;st.append(v);on.add(v)
            for w in G[v]:
                if w not in idx: sc(w);low[v]=min(low[v],low[w])
                elif w in on: low[v]=min(low[v],idx[w])
            if low[v]==idx[v]:
                comp=[]
                while True:
                    w=st.pop();on.discard(w);comp.append(w)
                    if w==v:break
                sccs.append(comp)
        for k in kids:
            if k not in idx: sc(k)
        for comp in sccs:
            if len(comp)>1:
                pairs={f'{a}->{b}':W[(a,b)][:2] for a in comp for b in comp if (a,b) in W}
                res.append({'crate':crate,'parent':'::'.join(p) or '(root)','scc':sorted(comp),'pairs':pairs})
json.dump(res,open(S+'/cycles.json','w'),indent=1)
print(len(res))
for r in res: print(r['crate'],r['parent'],r['scc'])
