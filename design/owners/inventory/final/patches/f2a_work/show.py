import json,sys,os
REPO='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/'
R={}
for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/ledger.jsonl'):
    r=json.loads(l); R[r['concept']]=r
blocks=json.load(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/patches/f2a_work/blocks.json'))
a,b=int(sys.argv[1]),int(sys.argv[2])
ctx=int(sys.argv[3]) if len(sys.argv)>3 else 6
for i in range(a,min(b,len(blocks))):
    s,cl=blocks[i]
    print(f'=== #{i} {s}')
    f,ln=s.rsplit(':',1);ln=int(ln)
    try:
        L=open(REPO+f).read().split('\n')
        for j in range(max(0,ln-3),min(len(L),ln+ctx)):
            print(f'   {j+1}: {L[j][:150]}')
    except Exception as e: print('  ERR',e)
    for c,k,st in cl:
        r=R[c]
        imps=[(x['at'],x['kind']) for x in r['implementations']]
        print(f'  - [{k}] {c!r} ({st}) def={r["definition"][:120]!r}')
        print(f'      owner_now={r["owner_now"]} n={len(imps)} :: '+'; '.join(f'{a}/{k[0]}' for a,k in imps[:8]))
