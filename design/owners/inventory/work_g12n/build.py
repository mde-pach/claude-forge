import json,re,glob,sys
sys.path.insert(0,'.')
from groups import G
info=json.load(open('info.json')); items=json.load(open('items.json'))
raw=set(json.load(open('../final/_g12_raw.json')))
spec={}
for f in glob.glob('/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/spec/*.md'):
    for l in open(f):
        m=re.match(r'\s*-\s+\*\*(\d\d\.\d+)\*\*\s+(.*)',l)
        if m: spec[m.group(1)]=m.group(2).strip()
mp={}; err=[]
for can,d,mem in G:
    for m in mem:
        if m not in raw: err.append('missing '+m)
        if m in mp: err.append('dup '+m)
        mp[m]=(can,d)
def clean(s):
    s=re.sub(r'\s+',' ',s).replace('\t',' ')
    s=re.sub(r'\*\*|`','',s)
    return s if len(s)<=200 else s[:197].rsplit(' ',1)[0]+'...'
for n in raw:
    if n in mp: continue
    its=items.get(n,[])
    if its and its[0] in spec: d=clean(spec[its[0]])
    else:
        at=(info[n]['at'] or ['?'])[0]
        at=re.sub(r';.*','',at)
        for ds in info[n]['desc']:
            m=re.search(r'invariant 2: .*?\(([^)]*)\)',ds)
            if m and at.startswith('ARCH'): at=m.group(1); break
        d=f"{n}, as {('stated in ' if at.startswith(('spec','ARCH','design','CONTRIB','README')) else 'held in ')}{at}"
    mp[n]=(n,clean(d))
print('\n'.join(err) or 'no errors')
with open('../final/names-g12-spec-docs.tsv','w') as f:
    for n in sorted(raw,key=str.lower):
        c,d=mp[n]; f.write(f"{n}\t{c}\t{d}\n")
print(len(raw),len({v[0] for v in mp.values()}))
