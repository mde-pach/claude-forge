import json
L={}
for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/ledger.jsonl'):
    r=json.loads(l); L[r['concept']]=r
P='/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/patches/'
for f in ['f2-split-a','f2-split-b']:
    for i,l in enumerate(open(P+f+'.jsonl'),1):
        o=json.loads(l)
        if o['op']=='merge':
            for c in [o['into']]+o['from']:
                if c not in L: print(f,i,'MISSING concept',c)
        if o['op']!='set': continue
        c=o['concept']; r=L.get(c); fl=o['fields']
        if not r: print(f,i,'NEWCONCEPT?',c); 
        old=r['status'] if r else None
        print(f"{f}:{i} [{c}] {old}->{fl.get('status',old)} now:{fl.get('owner_now','=')} ")
        if 'implementations' in fl and r:
            a={(x['at'],x['kind']) for x in r['implementations']}; b={(x['at'],x['kind']) for x in fl['implementations']}
            print("   -",sorted(a-b)); print("   +",sorted(b-a))
        print("   why:",o['why'][:400])
