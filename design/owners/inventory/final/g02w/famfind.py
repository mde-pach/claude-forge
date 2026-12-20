exec(open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/final/g02w/locidx.py').read())
res=[]
for f in sorted(glob.glob('fam/g*.json')):
    g=os.path.basename(f).split('-')[0]
    d=json.load(open(f))
    for i,x in enumerate(d.get('findings',[])):
        if CG(x.get('concept')): continue  # handled by concept
        loc=locate(x.get('at',''))
        res.append(('fam/%s:F%d'%(g,i), loc[0] if loc else None, x.get('at')))
c=collections.Counter((r[0].split(':')[0], r[1][1] if r[1] else None) for r in res)
for k,v in sorted(c.items(),key=str): print(k,v)
json.dump(res,open('final/g02w/famfind_loc.json','w'))
