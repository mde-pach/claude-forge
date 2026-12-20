import json,glob,sys,re
B='/private/tmp/claude-503/s/086674814698/scratchpad/inv/'
pat=re.compile(sys.argv[1],re.I)
for f in sorted(glob.glob(B+'fam/g*.json'))+sorted(glob.glob(B+'ver/g*.json'))+sorted(glob.glob(B+'conv/fresh-*.json')):
    d=json.load(open(f)); g=f.split('/')[-2][0]+f.split('/')[-1][:3]
    for k in ('multi','findings','verdicts','missed'):
        for m in d.get(k,[]):
            t=json.dumps(m)
            if pat.search(t):
                print(g,k[0],':',t[:int(sys.argv[2]) if len(sys.argv)>2 else 300]);print()
