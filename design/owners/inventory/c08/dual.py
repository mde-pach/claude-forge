import json,collections
exec(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/c08/final.py').read().split("out=[];vis")[0])
dual=collections.defaultdict(list)
for it in items:
    if it['kind']!='use' or not it.get('resolves'): continue
    o=items[it['resolves'][0]]
    if o['crate']!=it['crate']: continue
    # the original is in a public module (it is in items) -> two public paths
    ua=[u for u in used[str(it['id'])] if u[0]!=it['crate'] and len(u)==3]
    uo=[u for u in used[str(o['id'])] if u[0]!=o['crate'] and len(u)==3]
    dual[it['crate']].append((it,o,len(set(x[2] for x in ua)),len(set(x[2] for x in uo))))
for c,L in dual.items():
    both=[x for x in L if x[2] and x[3]]
    print(c,len(L),'both-used',len(both), [ (x[0]['name'],x[2],x[3]) for x in both][:12])
json.dump({c:[(a['id'],o['id'],x,y) for a,o,x,y in L] for c,L in dual.items()},open(D+'/dual.json','w'))
