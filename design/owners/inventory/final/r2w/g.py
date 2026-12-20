import json,re,sys
# usage: g.py path[:line] [window]  -> records mentioning the place
L=[json.loads(l) for l in open('../ledger.jsonl')]
q=sys.argv[1]; w=int(sys.argv[2]) if len(sys.argv)>2 else 10
m=re.match(r'(.*?):(\d+)$',q); fl,ln=(m.group(1),int(m.group(2))) if m else (q,None)
def hit(p):
    m2=re.match(r'(.*?):(\d+)',p or ''); f2,l2=(m2.group(1),int(m2.group(2))) if m2 else (p,None)
    if f2!=fl: return False
    return ln is None or l2 is None or abs(l2-ln)<=w
for k,r in enumerate(L):
    hi=[i['at'] for i in r['implementations'] if hit(i['at'])]
    hf=[f for f in r.get('findings',[]) if hit(f['at']) or any(hit(o) for o in f.get('others',[]))]
    if hi or hf:
        print(f'#{k} {r["concept"]} ({r["status"]}) impl-hits={hi}')
        for f in hf: print('    F',f['code'],f['severity'],f['at'],'|',f['what'][:200])
