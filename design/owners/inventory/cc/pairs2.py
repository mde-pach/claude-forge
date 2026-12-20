import collections,itertools,sys
commits=[];cur=None
for l in open('log.txt'):
    l=l.rstrip('\n')
    if l.startswith('@@'): cur=[l[2:],[]];commits.append(cur)
    elif l and cur: cur[1].append(l)
def key(f):
    if f.startswith('crates/') and f.endswith('.rs') and '/tests/' not in f and not f.startswith('crates/forge-tests'): return f
    if f.startswith('packs/') or f.startswith('crates/') and ('/data/' in f): return f
    return None
cnt=collections.Counter();pc=collections.Counter()
for msg,fs in commits:
    ks=sorted(set(k for k in map(key,fs) if k))
    if len(ks)>20 or len(ks)<2: continue
    for k in ks: cnt[k]+=1
    for a,b in itertools.combinations(ks,2):
        ca=a.split('/')[1];cb=b.split('/')[1]
        if a.startswith('crates/') and b.startswith('crates/') and ca==cb: continue
        pc[(a,b)]+=1
rows=[(n,n/(cnt[a]+cnt[b]-n),a,b) for (a,b),n in pc.items() if n>=int(sys.argv[1])]
rows.sort(key=lambda r:(-r[0],-r[1]))
for n,j,a,b in rows: print(f"{n:3d} {j:.2f} {a}  <->  {b}")
