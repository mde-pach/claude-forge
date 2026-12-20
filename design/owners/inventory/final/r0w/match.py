import json,re,sys
L=[json.loads(l) for l in open('../ledger.jsonl')]
def places(r):
    ps=[]
    for im in r.get('implementations',[]):
        ps.append(im.get('at',''))
    for f in r.get('findings',[]):
        ps.append(f.get('at','')); ps+=f.get('others',[])
    return ps
def split(p):
    m=re.match(r'(.*?):(\d+)',p or '')
    return (m.group(1),int(m.group(2))) if m else (p,None)
idx={}
for k,r in enumerate(L):
    for p in places(r):
        fl,ln=split(p); idx.setdefault(fl,[]).append((ln,k))
C=json.load(open('cands.json'))
sel=sys.argv[1:] 
for c in C:
    if sel and c['cid'] not in sel: continue
    ps=[c['at']]+c.get('others',[])
    score={}
    for p in ps:
        fl,ln=split(p)
        for (l2,k) in idx.get(fl,[]):
            if ln is None or l2 is None: d=0.3
            elif abs(ln-l2)<=15: d=1
            else: d=0.1
            score[k]=score.get(k,0)+d
    top=sorted(score.items(),key=lambda x:-x[1])[:6]
    print('=====',c['cid'],c['code'],c['concept'],'|',c['at'],c.get('others'))
    print('   WHAT:',c['what'][:300])
    for k,s in top:
        if s<1: continue
        r=L[k]
        print(f'  [{s:.1f}] #{k} {r["concept"]} ({r["status"]}) impl={[i["at"] for i in r["implementations"]][:5]}')
        for f in r.get('findings',[]):
            print('       F',f['code'],f['severity'],f['at'],'|',f['what'][:160])
