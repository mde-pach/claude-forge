import json,re,sys
B='/private/tmp/claude-503/s/086674814698/scratchpad/inv/'
idx=json.load(open(B+'work_r1f/idx.json'))
pats=[re.compile(p,re.I) for p in sys.argv[1:]]
n=int(__import__('os').environ.get('N','700'))
for s,c,t,r in idx:
    if s.endswith(':concept'): continue
    if all(p.search(t) for p in pats):
        print('--',s,'::',c[:80]); print('  ',t[:n])
