import json,glob,collections,re,sys
FAM={'spec','docs-ci'}
names=collections.Counter(); src=collections.defaultdict(set)
def add(c,s):
    if isinstance(c,str) and c.strip():
        names[c.strip()]+=1; src[c.strip()].add(s)
def rows(f):
    for l in open(f):
        l=l.strip()
        if not l: continue
        try: r=json.loads(l)
        except: continue
        yield r
for f in glob.glob('p1/*.jsonl')+glob.glob('close/*.rows.jsonl')+glob.glob('close/*.findings.jsonl')+glob.glob('close/*.items.jsonl'):
    for r in rows(f):
        if not isinstance(r,dict): continue
        if r.get('family') in FAM:
            if r.get('verdict')=='refuted': continue
            add(r.get('concept'),f)
d=json.load(open('fam/g12-spec-docs.json'))
for c in d['concepts']: add(c['concept'],'fam')
for c in d['multi']: add(c['concept'],'fam-multi')
for c in d['findings']:
    if c.get('family') in FAM or 'family' not in c: add(c.get('concept'),'fam-find')
for f in glob.glob('ver/*.json')+glob.glob('close/*.ver.json'):
    try: v=json.load(open(f))
    except: continue
    for m in v.get('missed',[]) if isinstance(v,dict) else []:
        if isinstance(m,dict) and m.get('family') in FAM: add(m.get('concept'),f+':missed')
for f in glob.glob('conv/fresh-r*.json'):
    v=json.load(open(f))
    for m in v.get('fresh',[]):
        if m.get('family') in FAM and m.get('verdict','confirmed')!='refuted': add(m.get('concept'),f)
json.dump({k:sorted(src[k]) for k in names},open('final/_g12_raw.json','w'),indent=0)
print(len(names))
