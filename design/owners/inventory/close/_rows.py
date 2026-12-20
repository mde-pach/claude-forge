import json,sys
S='/private/tmp/claude-503/s/086674814698/scratchpad/inv'
for l in open(S+'/p1/p09.jsonl'):
  r=json.loads(l)
  if r['file'].endswith(sys.argv[1]):
    print(r.get('line'), r.get('label') or r.get('type'), '|', r['concept'],'|',r['kind'],r['family'],r.get('same_as'),r.get('rules',''),'|',r['note'][:160])
