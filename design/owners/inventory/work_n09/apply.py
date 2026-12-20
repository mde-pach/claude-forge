import json,collections,sys
sys.path.insert(0,'.')
from clusters import C
raw=list(json.load(open('raw.json')))
low=collections.defaultdict(list)
for r in raw: low[r.lower()].append(r)
assign={}; multi=[]; nomatch=[]
for canon,(defn,names) in C.items():
    for n in names:
        n=n.lower(); hits=[]
        if n.startswith('^'):
            hits=[r for r in raw if r.lower().startswith(n[1:])]
        else: hits=low.get(n,[])
        if not hits: nomatch.append((canon,n))
        for h in hits:
            if h in assign and assign[h]!=canon: multi.append((h,assign[h],canon))
            assign[h]=canon
print('nomatch',len(nomatch)); [print('  NM',c,'|',n) for c,n in nomatch]
print('multi',len(multi)); [print('  MU',*m) for m in multi]
un=[r for r in raw if r not in assign]
print('unassigned',len(un))
open('unassigned.txt','w').write('\n'.join(sorted(un,key=str.lower)))
