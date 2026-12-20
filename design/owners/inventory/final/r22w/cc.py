import collections,itertools,os,sys
W=os.path.dirname(__file__)
commits=[];cur=None
for l in open(W+'/log.txt'):
    l=l.strip()
    if l.startswith('@@'): cur=[];commits.append(cur);continue
    if l: cur.append(l)
def mod(p):
    if p.startswith('crates/'):
        parts=p.split('/')
        if len(parts)>3 and parts[2]=='src':
            m=parts[3].replace('.rs','')
            return parts[1]+'::'+m
        return parts[1]+'::'+(parts[2] if len(parts)>2 else '')
    return None
fc=collections.Counter();pc=collections.Counter()
for c in commits:
    fs=sorted(set(f for f in c if f.endswith('.rs') and f.startswith('crates/')))
    if len(fs)>25: continue
    for f in fs: fc[f]+=1
    for a,b in itertools.combinations(fs,2):
        if mod(a)!=mod(b): pc[(a,b)]+=1
out=[]
for (a,b),n in pc.items():
    if n<3: continue
    j=n/(fc[a]+fc[b]-n)
    out.append((n,round(j,2),a,b))
out.sort(key=lambda x:(-x[0],-x[1]))
for o in out: print(*o,sep='\t')
