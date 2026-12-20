import json,re,sys
L=[json.loads(l) for l in open('../ledger.jsonl')]
def split(p):
    m=re.match(r'(.*?):(\d+)',p or '')
    return (m.group(1),int(m.group(2))) if m else (p,None)
C=json.load(open('cands.json'))
sel=sys.argv[1:]
for c in C:
    if sel and c['cid'] not in sel: continue
    ps=[c['at']]+c.get('others',[])
    S=[split(p) for p in ps]
    print('=====',c['cid'],c['code'],c['severity'],c['concept'],'|',c['at'],c.get('others'))
    print('   WHAT:',c['what'][:400])
    if c.get('input'): print('   IN:',c['input'][:200])
    best=[]
    for k,r in enumerate(L):
        for f in r.get('findings',[]):
            fp=[split(p) for p in [f['at']]+f.get('others',[])]
            sc=0
            for (a,b) in S:
                for (x,y) in fp:
                    if a==x and (b is None or y is None or abs(b-y)<=12): sc+=1;break
            if sc: best.append((sc,k,f))
    best.sort(key=lambda t:-t[0])
    for sc,k,f in best[:5]:
        print(f'   [{sc}] #{k} {L[k]["concept"]} :: {f["code"]} {f["severity"]} {f["at"]} | {f["what"][:170]}')
