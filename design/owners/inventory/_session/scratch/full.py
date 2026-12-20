import json,sys,re
L=[json.loads(l) for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/ledger.jsonl')]
c=sys.argv[1]
for r in L:
    if r['concept']==c:
        if len(sys.argv)>2:
            for f in r['findings']:
                if re.search(sys.argv[2],f['at']): print(json.dumps(f,ensure_ascii=False,indent=0))
        else:
            r2=dict(r); print(json.dumps(r2,ensure_ascii=False,indent=0))
