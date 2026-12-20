import json,re
P='final/ledger-g04-tools.jsonl'
L=[json.loads(l) for l in open(P)]
ch=[]
for r in L:
    if r['status']!='single': continue
    have={i['at'] for i in r['implementations']}
    added=False
    for f in r['findings']:
        if f['code']!='DUP' or not f['at'].startswith('crates/'): continue
        for o in f['others']:
            if o.startswith('crates/') and o not in have:
                r['implementations'].append({'at':o,'kind':'copy','same_as':[f['at']]}); have.add(o); added=True
        if f['at'] not in {i['at'] for i in r['implementations']}:
            r['implementations'].append({'at':f['at'],'kind':'copy','same_as':[r['owner_now']] if r['owner_now']!='none' else f['others'][:1]}); added=True
    if added:
        differ=r['differences'] or any(f['code']=='DUP' and f['severity']=='defect' for f in r['findings'])
        r['status']='multi-differ' if differ else 'multi-same'
        if r['status']=='multi-differ' and not r['differences']:
            for f in r['findings']:
                if f['code']=='DUP' and f['severity']=='defect':
                    r['differences'].append({'input':f['input'],'answers':[f['what']]})
        ch.append((r['concept'],r['status']))
with open(P,'w') as w:
    for r in L: w.write(json.dumps(r,ensure_ascii=False)+'\n')
for c in ch: print(c)
from collections import Counter
print(Counter(r['status'] for r in L), sum(len(r['findings']) for r in L))
