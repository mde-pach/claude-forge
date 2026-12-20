import json,glob,re,sys
B='/private/tmp/claude-503/s/086674814698/scratchpad/inv/'
REF=re.compile(r'(?:crates|packs|tests|spec|bench|scripts|docs|xtask)/[\w./+-]+?\.(?:rs|yaml|yml|md|json|toml|py|sh)(?::(\d+))?')
REF2=re.compile(r'((?:crates|packs|tests|spec|scripts|docs)/[\w./+-]+?\.(?:rs|yaml|yml|md|json|toml|py|sh))(?::(\d+)(?:-(\d+))?)?')
items=[]
def add(src,obj):
    t=json.dumps(obj)
    refs=[(m.group(1),int(m.group(2)) if m.group(2) else None, int(m.group(3)) if m.group(3) else None) for m in REF2.finditer(t)]
    items.append((src,obj,t,refs))
for f in sorted(glob.glob(B+'fam/g*.json')):
    d=json.load(open(f)); g=f.split('/')[-1][:3]
    for i,m in enumerate(d.get('multi',[])): add(f'{g}.multi{i}',m)
    for i,m in enumerate(d.get('findings',[])): add(f'{g}.find{i}',m)
    for i,m in enumerate(d.get('concepts',[])):
        if m.get('multi'): add(f'{g}.conc{i}',m)
for f in sorted(glob.glob(B+'ver/g*.json')):
    d=json.load(open(f)); g='v'+f.split('/')[-1][1:3]
    for i,m in enumerate(d.get('verdicts',[])): add(f'{g}.verd{i}',m)
    for i,m in enumerate(d.get('missed',[])): add(f'{g}.miss{i}',m)
for f in sorted(glob.glob(B+'conv/fresh-*.json')):
    d=json.load(open(f)); g=f.split('/')[-1][:-5]
    for i,m in enumerate(d['fresh']): add(f'{g}.{i}',m)
print(len(items),file=sys.stderr)
def refs_of(c):
    t=json.dumps(c['implementations'])
    return [(m.group(1),int(m.group(2)) if m.group(2) else None) for m in REF2.finditer(t)]
def near(a,b):
    if a[0]!=b[0]: 
        return 0
    if a[1] is None or b[1] is None: return 0.3
    hi=b[2] or b[1]
    return 1 if b[1]-4<=a[1]<=hi+4 else 0.15
which=sys.argv[1]
d=json.load(open(B+f'conv/{which}.json'))
for ci,c in enumerate(d['candidates']):
    cr=refs_of(c)
    scored=[]
    for src,obj,t,refs in items:
        s=0; hit=set()
        for r in cr:
            best=max((near(r,x) for x in refs),default=0)
            if best>=1: hit.add(r)
            s+=best
        if s>0: scored.append((len(hit),s,src,t))
    scored.sort(key=lambda x:(-x[0],-x[1]))
    print(f'##### {which}#{ci} [{c["concept"]}] nrefs={len(cr)}')
    print('  CAND:',c['what'][:300])
    for h,s,src,t in scored[:4]:
        print(f'   -> {src} hits={h} s={s:.1f} :: {t[:330]}')
