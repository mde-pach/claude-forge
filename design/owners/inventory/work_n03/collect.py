import json,glob,collections
FAM={'units-placement','project-facts','conditions-plan'}
names=collections.defaultdict(list)  # name -> list of (src, at, label/what)
def add(n,src,info):
    if not n: return
    n=n.strip()
    names[n].append((src,info))
for f in sorted(glob.glob('p1/*.jsonl')+glob.glob('close/*.rows.jsonl')+glob.glob('close/*.findings.jsonl')):
    for l in open(f):
        l=l.strip()
        if not l: continue
        try: r=json.loads(l)
        except: continue
        if r.get('family') not in FAM: continue
        if r.get('verdict')=='refuted': continue
        at=r.get('at') or (str(r.get('file'))+':'+str(r.get('line')))
        add(r.get('concept'),f,(at, r.get('label') or r.get('code'), (r.get('note') or r.get('what') or r.get('summary') or '')[:200], r.get('kind')))
d=json.load(open('fam/g03-model.json'))
for c in d['concepts']:
    for row in c['rows']:
        add(c['concept'],'fam',(row.get('at'),row.get('label'),row.get('note','')[:200],row.get('kind')))
for fd in d['findings']:
    add(fd.get('concept'),'famF',(fd.get('at'),fd.get('code'),fd.get('what','')[:200],''))
SEL=["whether a version is in a range","activation condition of a cross-language service pack","where a tool is configured (pack activation condition)","environment setup of a package manager vs the manager fact","whether a planned item binds someone here"]
for f in glob.glob('conv/fresh-r*.json'):
    for x in json.load(open(f))['fresh']:
        if x['verdict']=='confirmed' and x['concept'] in SEL:
            add(x['concept'],'fresh',(x['implementations'][0] if x['implementations'] else '', '', x['what'][:200],''))
json.dump(names,open('work_n03/names.json','w'),indent=0)
print(len(names))
