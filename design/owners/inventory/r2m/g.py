import json,glob,re,sys
B='/private/tmp/claude-503/s/086674814698/scratchpad/inv/'
items=[]
for f in sorted(glob.glob(B+'fam/g*.json')):
    d=json.load(open(f)); g=f.split('/')[-1][:3]
    for k in ('multi','findings','concepts'):
        for i,m in enumerate(d.get(k,[])): items.append((f'{g}.{k[:4]}{i}',json.dumps(m)))
for f in sorted(glob.glob(B+'ver/g*.json')):
    d=json.load(open(f)); g='v'+f.split('/')[-1][1:3]
    for k in ('verdicts','missed'):
        for i,m in enumerate(d.get(k,[])): items.append((f'{g}.{k[:4]}{i}',json.dumps(m)))
for f in sorted(glob.glob(B+'conv/fresh-*.json')):
    d=json.load(open(f)); g=f.split('/')[-1][:-5]
    for i,m in enumerate(d['fresh']): items.append((f'{g}.{i}',json.dumps(m)))
lim=int(sys.argv[1]) if sys.argv[1].isdigit() else 10
args=sys.argv[2:] if sys.argv[1].isdigit() else sys.argv[1:]
pats=[re.compile(p,re.I) for p in args]
n=0
for src,t in items:
    if all(p.search(t) for p in pats):
        n+=1
        if n>lim: continue
        m=pats[0].search(t); s=max(0,m.start()-150)
        print(src,'::',t[:140].replace('\n',' '),' ... ',t[s:m.end()+200].replace('\n',' '))
print('total',n)
print('----')
