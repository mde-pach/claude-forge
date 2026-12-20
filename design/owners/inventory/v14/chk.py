import json,re,sys
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/'
ok=bad=0;bads=[]
cache={}
def line(p,l):
    if p not in cache:
        try: cache[p]=open(R+p).read().split('\n')
        except: cache[p]=None
    t=cache[p]
    if t is None or l<1 or l>len(t): return None
    return t[l-1]
for raw in open('close/c14-modules.items.jsonl'):
    d=json.loads(raw)
    for m in re.finditer(r'((?:crates|tests)/[\w\-/\.]+\.rs):(\d+) `([^`]+)`',d['evidence']):
        p,l,q=m.group(1),int(m.group(2)),m.group(3)
        L=line(p,l)
        if L is not None and q.strip()[:40] in L: ok+=1
        else: bad+=1;bads.append((d['item'],p,l,q[:60],(L or '')[:80]))
print(ok,bad)
for b in bads[:40]: print(b)
