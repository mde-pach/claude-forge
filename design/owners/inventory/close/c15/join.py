import json
S='/private/tmp/claude-503/s/086674814698/scratchpad/inv/p1/'
rows=[]
for b in ['p12','p13','p14']:
  for l in open(S+b+'.jsonl'):
    r=json.loads(l); r['_b']=b
    if 'forge-packs/src' in (r.get('file') or ''): rows.append(r)
idx={}
for r in rows: idx.setdefault((r['file'],r.get('line')),[]).append(r)
items=[json.loads(l) for l in open('items.jsonl')]
miss=0; used=set()
for it in items:
  rs=idx.get((it['file'],it['line']))
  if rs:
    it['rows']=[{k:r.get(k) for k in ('_b','id','label','concept','family','kind','same_as','rules','note')} for r in rs]
    used.add((it['file'],it['line']))
  else: it['rows']=[]; miss+=1
json.dump(items,open('joined.json','w'))
print('items',len(items),'missing rows',miss,'rows',len(rows),'unmatched rows',sum(1 for k in idx if k not in used))
for k in idx:
  if k not in used: print('UNMATCHED',k,[r.get('label') for r in idx[k]])
