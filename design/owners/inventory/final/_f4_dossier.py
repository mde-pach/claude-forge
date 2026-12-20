import sys,json
sys.path.insert(0,'/private/tmp/claude-503/s/086674814698/scratchpad/inv/final')
from _f4_build import *
D='/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/f4w/'
allq=[(r,quality(r)) for r in target]
json.dump([r['concept'] for r,q in allq],open(D+'order.json','w'))
B=75
for b in range(0,len(allq),B):
    out=[]
    for k,(r,q) in enumerate(allq[b:b+B],b):
        st,o,s,parts,ev,tag,d=q
        out.append(f"#{k}{'*' if st else ''} {r['concept']} [{r['family'][:8]},{r['status'][6:] or r['status']}] o={o}")
        out.append(f"  S: {r['owner_should'][:120]}")
        e=enf(r); 
        if e and e[:60]!=r['owner_should'][:60]: out.append(f"  E: {e[:110]}")
        for i in r['implementations'][:4]:
            p,n,t=site(i['at']); out.append(f"   {i['kind'][:3]} {p.replace('crates/','').replace('/src/','/')}:{n} {(t or '?').strip()[:80]}")
        if d.get('rx'): out.append(f"  A: {d['rx'][:70]} {d['cov']}/{len(d['sites'])} h{len(d['hits'])}")
    open(D+f'b{b//B}.txt','w').write('\n'.join(out))
