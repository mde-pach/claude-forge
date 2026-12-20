import json,sys,os
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/'
L=[json.loads(l) for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/ledger.jsonl')]
d={r['concept']:r for r in L}
items=[l.rstrip('\n') for l in open(sys.argv[1])]
a,b=int(sys.argv[2]),int(sys.argv[3]); n=int(sys.argv[4]) if len(sys.argv)>4 else 8
kinds=set((sys.argv[5] if len(sys.argv)>5 else 'owner,copy,delegate,glue').split(','))
for i in range(a,min(b,len(items))):
  r=d[items[i]]
  print(f'##### {i} {items[i]} [{r["status"]}] now={r["owner_now"]}')
  for im in r['implementations']:
    if im['kind'] not in kinds: continue
    at=im['at']; f,_,ln=at.rpartition(':')
    if not f: f=at; ln='1'
    try: ln=int(ln)
    except: f=at; ln=1
    p=R+f
    if not os.path.isfile(p): print('  --',im['kind'],at,'MISSING'); continue
    lines=open(p,errors='replace').read().split('\n')
    s=max(ln-1,0)
    print(f'  -- {im["kind"]} {at}')
    for k in range(s,min(s+n,len(lines))): print('    |'+lines[k][:150])
