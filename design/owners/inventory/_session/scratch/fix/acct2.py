import json,re,os,sys,collections
sys.argv=['x']
exec(open('acct.py').read())
P='/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/patches/'
drops=[]
for i,l in enumerate(open(P+'f1-refuted.jsonl'),1):
    o=json.loads(l)
    if o['op']=='drop_finding': drops.append((i,o['concept'],o['match']['code'],o['match']['at'],o['why'][:160]))
fs=json.load(open('final_status.json'))
for k,v in fs.items():
    if v[0]!='UNACCOUNTED': continue
    ob=SRC[k]['obj']; p,l=norm_at(ob.get('at')); code=ob.get('code')
    m=[d for d in drops if d[2]==code and norm_at(d[3])==(p,l)]
    if m: fs[k]=['refuted','-','-','dropped by f1-refuted.jsonl:%d (%s): %s'%(m[0][0],m[0][1],m[0][4])]
    else: print('STILL',k,code,p,l)
json.dump(fs,open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/accounting.json','w'),indent=0)
print(collections.Counter(v[0] for v in fs.values()))
