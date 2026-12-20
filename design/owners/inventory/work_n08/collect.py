import json,glob,collections
FAM={'packs-loading-model','apply-writing'}
src=collections.defaultdict(set)
def add(c,where):
    if c and isinstance(c,str): src[c.strip()].add(where)
def jl(f):
    for l in open(f):
        l=l.strip()
        if l:
            try: yield json.loads(l)
            except: pass
for f in sorted(glob.glob('p1/*.jsonl'))+sorted(glob.glob('close/*.rows.jsonl'))+sorted(glob.glob('close/*.findings.jsonl'))+sorted(glob.glob('close/*.items.jsonl')):
    for d in jl(f):
        if d.get('family') in FAM: add(d.get('concept'),f.split('/')[-1])
d=json.load(open('fam/g08-packs-apply.json'))
for k in ('concepts','multi','findings'):
    for e in d[k]: add(e.get('concept'),'fam:'+k)
for f in sorted(glob.glob('close/*.ver.json')):
    for m in json.load(open(f)).get('missed',[]):
        if isinstance(m,dict) and m.get('family') in FAM: add(m.get('concept'),f.split('/')[-1]+':missed')
json.dump({k:sorted(v) for k,v in src.items()},open('work_n08/raw.json','w'),indent=0)
print(len(src))
n=0
for r in ('r0','r1','r2'):
    for e in json.load(open(f'conv/fresh-{r}.json'))['fresh']:
        n+=1
print('fresh',n)
