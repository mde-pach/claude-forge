import collections,itertools
commits=[];cur=None
for l in open('log.txt'):
    l=l.rstrip('\n')
    if l.startswith('@@'): cur=[l[2:],[]];commits.append(cur)
    elif l and cur: cur[1].append(l)
cnt=collections.Counter();pc=collections.Counter()
def top(f):
    p=f.split('/')
    return '/'.join(p[:2])
for msg,fs in commits:
    ks=sorted(set(f for f in fs if f.startswith('packs/') and '/tests/' not in f))
    if len(ks)>25 or len(ks)<2: continue
    for k in ks: cnt[k]+=1
    for a,b in itertools.combinations(ks,2):
        if top(a)==top(b): continue
        pc[(a,b)]+=1
rows=sorted([(n,a,b) for (a,b),n in pc.items() if n>=3],reverse=True)
for r in rows[:60]: print(*r)
