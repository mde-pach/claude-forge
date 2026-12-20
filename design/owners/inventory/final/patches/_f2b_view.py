import json,sys
R={}
for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/ledger.jsonl'):
    r=json.loads(l); R[r['concept']]=r
half=json.load(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/patches/_f2b_sites.data'))
ROOT='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/'
ctx=int(sys.argv[3]) if len(sys.argv)>3 else 10
for i in range(int(sys.argv[1]),int(sys.argv[2])):
    s,rs=half[i]
    print('='*20,i,s)
    for c,k,st in rs:
        r=R.get(c)
        if not r: print('  MISSING',c);continue
        imps=r['implementations']
        print(f"  [{k}] {c!r} ({r['status']}, fam {r['family']}, {len(imps)} impl)\n     def: {r['definition'][:220]}\n     now: {r['owner_now']} | should: {str(r['owner_should'])[:150]}")
        print('     impls:',', '.join(f"{x['at']}({x['kind']})" for x in imps[:8]))
    f,ln=s.rsplit(':',1); ln=int(ln)
    try:
        L=open(ROOT+f).read().split('\n')
        for j in range(max(0,ln-ctx//2-1),min(len(L),ln+ctx)):
            print(f"   {j+1:5}| {L[j][:160]}")
    except Exception as e: print(e)
