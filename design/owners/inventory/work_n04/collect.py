import json,glob,collections,re,os
os.chdir('/private/tmp/claude-503/s/086674814698/scratchpad/inv')
G={'tool-run','tool-resolution-provision'}
codes=json.load(open('close/codes-map.json'))
names=collections.defaultdict(list)  # name -> [(source, loc, family, kind)]
loc2fam=collections.defaultdict(set)
file2fam=collections.defaultdict(collections.Counter)
def jl(fn):
    for l in open(fn):
        l=l.strip()
        if l:
            try: yield json.loads(l)
            except: pass
def loc(x):
    if x.get('at'): return x['at']
    if x.get('file'): return f"{x['file']}:{x.get('line','')}"
    return ''
rowfiles=sorted(glob.glob('p1/*.jsonl'))+sorted(glob.glob('close/*.rows.jsonl'))+sorted(glob.glob('close/*.findings.jsonl'))
for fn in rowfiles:
    for x in jl(fn):
        f=x.get('family'); L=loc(x)
        if L: loc2fam[L].add(f); file2fam[L.split(':')[0]][f]+=1
        if f in G and x.get('concept'):
            names[x['concept'].strip()].append((fn,L,f,x.get('kind') or x.get('code')))
# close ver missed (dicts with family)
for fn in sorted(glob.glob('close/*.ver.json')):
    d=json.load(open(fn))
    for m in d.get('missed',[]):
        if isinstance(m,dict) and m.get('family') in G and m.get('concept'):
            names[m['concept'].strip()].append((fn+'#missed',m.get('at',''),m['family'],m.get('code')))
# fam g04
d=json.load(open('fam/g04-tools.json'))
for c in d['concepts']:
    names[c['concept'].strip()].append(('fam/g04',(c['rows'] or [''])[0],'fam',None))
for c in d['multi']:
    names[c['concept'].strip()].append(('fam/g04#multi','','fam',None))
for f in d['findings']:
    names[f['concept'].strip()].append(('fam/g04#finding',f.get('at',''),'fam',f.get('code')))
# ver g04 missed: quoted names
v=json.load(open('ver/g04-tools.json'))
for m in v['missed']:
    for q in re.findall(r"'([^']{6,})'",m):
        names[q.strip()].append(('ver/g04#missed','','ver',None))
# fresh confirmed: assign by implementation locations
def famof(L):
    if L in loc2fam: return loc2fam[L]
    fpath=L.split(':')[0]
    if fpath in file2fam: return {file2fam[fpath].most_common(1)[0][0]}
    return set()
fresh_assign=[]
for fn in sorted(glob.glob('conv/fresh-r*.json')):
    for x in json.load(open(fn))['fresh']:
        if x.get('verdict')!='confirmed': continue
        locs=[re.match(r'(\S+?:\d+)',i) for i in x.get('implementations',[])]
        locs=[m.group(1) for m in locs if m]
        fams=collections.Counter()
        for L in locs:
            for f in famof(L): fams[f]+=1
        ing=sum(fams[f] for f in G)
        fresh_assign.append((fn,x['concept'],dict(fams)))
        if ing>0 and ing>=max(fams.values()):
            names[x['concept'].strip()].append((fn,locs[0] if locs else '','fresh',None))
json.dump({k:v for k,v in names.items()},open('work_n04/raw.json','w'),indent=0)
json.dump(fresh_assign,open('work_n04/fresh_assign.json','w'),indent=0)
print(len(names))
