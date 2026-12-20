import json,glob,collections
FAM={'ecosystems','extensions','sdk','cli-composition','other'}
src=collections.defaultdict(set)
allfam=collections.defaultdict(collections.Counter)
def add(c,where):
    if c and isinstance(c,str): src[c.strip()].add(where)
def jl(f):
    for l in open(f):
        l=l.strip()
        if l:
            try: yield json.loads(l)
            except: pass
files=sorted(glob.glob('p1/*.jsonl'))+sorted(glob.glob('close/*.rows.jsonl'))+sorted(glob.glob('close/*.findings.jsonl'))+sorted(glob.glob('close/*.items.jsonl'))
for f in files:
    for d in jl(f):
        c=d.get('concept')
        if isinstance(c,str): allfam[c.strip()][d.get('family')]+=1
        if d.get('family') in FAM: add(c,f.split('/')[-1])
d=json.load(open('fam/g09-code-cli.json'))
for k in ('concepts','multi','findings','rule_findings'):
    if isinstance(d[k],list):
        for e in d[k]: add(e.get('concept'),'fam:'+k)
for f in sorted(glob.glob('close/*.ver.json')):
    for m in json.load(open(f)).get('missed',[]):
        if isinstance(m,dict) and m.get('family') in FAM: add(m.get('concept'),f.split('/')[-1]+':missed')
json.dump({k:sorted(v) for k,v in src.items()},open('work_n09/raw.json','w'),indent=0)
json.dump({k:dict(v) for k,v in allfam.items()},open('work_n09/allfam.json','w'))
print(len(src))
# fresh
for r in ('r0','r1','r2'):
    for e in json.load(open(f'conv/fresh-{r}.json'))['fresh']:
        if e.get('verdict')!='confirmed': continue
        c=e['concept']; print(r,'|',c,'|',dict(allfam.get(c,{})),'|',c in src,'|',' ; '.join(i[:70] for i in e['implementations'][:3]))
FRESH=["finding before the run decides what it means (candidate)","what a form code reads (form input)","a sandbox value found on this machine","stdout closed error","TypeScript source extensions","pack settings handed to an extension","calling an engine function or pack check by name","note of an unavailable tool given to pack code","column of a finding relayed by pack code","call of a declared tool's operation and its answer","unreadable-request text"]
for c in FRESH: add(c,'conv:fresh')
MISSED=["length of the supply-chain release cooldown","placeholder filling of a template","whether a path is a glob pattern","unresolved-import pattern of a tool file","keyword `type` read in TypeScript source","text of a declined or off decision at forge apply","spec references in pack data comments"]
for c in MISSED: add(c,'ver:g09:missed')
json.dump({k:sorted(v) for k,v in src.items()},open('work_n09/raw.json','w'),indent=0)
print('total',len(src))
