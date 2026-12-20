import json,sys
L={}
for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/ledger.jsonl'):
    r=json.loads(l); L[r['concept']]=r
for c in sys.argv[1:]:
    r=L.get(c)
    if not r: print("MISSING",c); continue
    print("##",c,"|",r['status'],"| def:",r['definition'])
    print("  now:",r['owner_now'],"| should:",r['owner_should'])
    print("  impl:",[(i['at'],i['kind']) for i in r['implementations']])
    for d in r['differences']: print("  diff:",json.dumps(d)[:300])
    for f in r['findings']: print("  F:",f.get('code'),f.get('at'),f.get('what','')[:200])
    print("  enforce:",r.get('enforce','')[:300])
