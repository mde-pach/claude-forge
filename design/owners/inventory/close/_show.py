import json,sys
rows=[]
for b in ['p12','p13','p14']:
  for l in open(f'/private/tmp/claude-503/s/086674814698/scratchpad/inv/p1/{b}.jsonl'): rows.append(json.loads(l))
for f in sys.argv[1:]:
  for r in sorted([r for r in rows if r['file']=='crates/forge-packs/src/'+f],key=lambda r:r.get('line') or 0):
    print(r.get('line'),r.get('label') or r.get('type'),'|',r.get('concept'),'|',r.get('kind'),r.get('same_as') or '',r.get('rules') or '')
