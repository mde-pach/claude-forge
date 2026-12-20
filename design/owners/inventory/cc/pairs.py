import re,collections,itertools,sys
commits=[];cur=None
for l in open('log.txt'):
    l=l.rstrip('\n')
    if l.startswith('@@'):
        cur=[l[2:],[]];commits.append(cur)
    elif l and cur: cur[1].append(l)
def key(f):
    if not f.startswith('crates/'): return None
    if '/tests/' in f or f.startswith('crates/forge-tests'): return None
    if not f.endswith('.rs'): return None
    return f
cnt=collections.Counter();pc=collections.Counter();ex=collections.defaultdict(list)
for msg,fs in commits:
    ks=sorted(set(k for k in map(key,fs) if k))
    if len(ks)>15 or len(ks)<2: continue
    for k in ks: cnt[k]+=1
    for a,b in itertools.combinations(ks,2):
        ca=a.split('/')[1];cb=b.split('/')[1]
        if ca==cb and a.rsplit('/',1)[0]==b.rsplit('/',1)[0]: continue
        pc[(a,b)]+=1; ex[(a,b)].append(msg[:90])
rows=[]
for (a,b),n in pc.items():
    if n<3: continue
    j=n/(cnt[a]+cnt[b]-n)
    rows.append((n,j,a,b))
rows.sort(key=lambda r:(-r[1]*r[0]))
for n,j,a,b in rows[:int(sys.argv[1])]:
    print(f"{n:3d} {j:.2f} {a}  <->  {b}")
