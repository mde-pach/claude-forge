import json,copy
L={}
for l in open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/ledger.jsonl'):
    r=json.loads(l); L[r['concept']]=r
P='/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/patches/'
def run(files):
    S=copy.deepcopy(L)
    for f in files:
      for i,l in enumerate(open(P+f+'.jsonl'),1):
        o=json.loads(l)
        if o['op']=='merge':
            t=S[o['into']]
            for c in o['from']:
                s=S.pop(c,None)
                if s: t['implementations']+=[x for x in s['implementations'] if x not in t['implementations']]
        elif o['op']=='set' and o['concept'] in S: S[o['concept']].update(o['fields'])
    return S
A=run(['f2-split-a']); B=run(['f2-split-b']); AB=run(['f2-split-a','f2-split-b'])
for c in ["product texts restated in tests","whether a rule judges a path","units where a condition places something","shell quoting of a word","whether a path has a role"]:
    k=lambda r:{(x['at'],x['kind']) for x in r['implementations']}
    print("##",c)
    print("  A-only changes lost in AB:", sorted(k(A[c])-k(AB[c])))
    print("  AB extra vs A (from B):", sorted(k(AB[c])-k(A[c])))
