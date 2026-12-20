import json,collections,os
exec(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/c08/final.py').read().split("out=[];vis")[0])
groups=collections.defaultdict(lambda: collections.defaultdict(list))
for it in items:
    if it['kind'] in ('mod','use-glob'): continue
    o=origin(it)
    if o[0] is None: continue
    groups[it['name']][o].append(it)
res=[]
for n,g in groups.items():
    crates=set(o[0] for o in g)
    if len(g)>=2 and len(crates)>=2:
        res.append((n,g))
print(len(res))
for n,g in sorted(res):
    print(n, ' | '.join(f"{o[0]}::{'::'.join(o[1])}[{','.join(sorted(set(path(i) for i in L)))[:150]}]" for o,L in g.items()))
