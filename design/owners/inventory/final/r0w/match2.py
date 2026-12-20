import json,re,sys
L=[json.loads(l) for l in open('../ledger.jsonl')]
def split(p):
    m=re.match(r'(.*?):(\d+)',p or '')
    return (m.group(1),int(m.group(2))) if m else (p,None)
def places(r):
    ps=[im.get('at','') for im in r.get('implementations',[])]
    for f in r.get('findings',[]): ps.append(f.get('at','')); ps+=f.get('others',[])
    return ps
idx={}
for k,r in enumerate(L):
    for p in places(r):
        fl,ln=split(p); idx.setdefault(fl,[]).append((ln,k))
C=json.load(open('cands.json'))
sel=sys.argv[1:]
for c in C:
    if sel and c['cid'] not in sel: continue
    ps=[c['at']]+c.get('others',[])
    cf={split(p)[0] for p in ps}
    score={}
    for p in ps:
        fl,ln=split(p)
        for (l2,k) in idx.get(fl,[]):
            d=1 if (ln and l2 and abs(ln-l2)<=15) else (0.3 if (ln is None or l2 is None) else 0.1)
            score[k]=score.get(k,0)+d
    top=[x for x in sorted(score.items(),key=lambda x:-x[1])[:5] if x[1]>=1]
    print('=====',c['cid'],c['code'],c['severity'],c['concept'],'|',c['at'],c.get('others'))
    print('   WHAT:',c['what'][:400])
    if c.get('input'): print('   IN:',c['input'][:250])
    for k,s in top:
        r=L[k]
        print(f'  [{s:.1f}] #{k} {r["concept"]} ({r["status"]})')
        for f in r.get('findings',[]):
            fs={split(p)[0] for p in [f['at']]+f.get('others',[])}
            if fs & cf: print('       F',f['code'],f['severity'],f['at'],f.get('others',[])[:3],'|',f['what'][:220])
